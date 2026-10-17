use kinetra_core::{
    ClockId, CorrelationId, ExecutionEvent, ExecutionId, ExecutionTerminalReceipt, InvocationId,
    RuntimeGenerationId, RuntimeId,
};
use kinetra_protocol::{VerifiedGripperReceipt, VerifiedMotionReceipt};

/// One validated event retained by the bounded parent generation store.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RetainedExecutionEvent {
    /// Exact typed core event reconstructed after wire and causal validation.
    pub event: ExecutionEvent,
}

/// Evidence-complete result retained for one supervised invocation.
#[derive(Debug, Clone, PartialEq)]
pub struct SupervisedExecutionReceipt {
    /// Stable runtime identity.
    pub runtime_id: RuntimeId,
    /// Equality-only process generation.
    pub generation_id: RuntimeGenerationId,
    /// Worker-created invocation identity.
    pub invocation_id: InvocationId,
    /// Worker-created execution identity.
    pub execution_id: ExecutionId,
    /// Contiguous bounded event evidence copied before acknowledgement.
    pub events: Vec<RetainedExecutionEvent>,
    /// Successful receipt validated against the final event and physical observation.
    pub receipt: VerifiedMotionReceipt,
    /// Whether the complete recorder stream and successful receipt were retained.
    pub stream_complete: bool,
}

/// Evidence-complete result retained for one supervised gripper invocation.
#[derive(Debug, Clone, PartialEq)]
pub struct SupervisedGripperExecutionReceipt {
    /// Stable runtime identity.
    pub runtime_id: RuntimeId,
    /// Equality-only process generation.
    pub generation_id: RuntimeGenerationId,
    /// Worker-created invocation identity.
    pub invocation_id: InvocationId,
    /// Worker-created execution identity.
    pub execution_id: ExecutionId,
    /// Contiguous bounded event evidence copied before acknowledgement.
    pub events: Vec<RetainedExecutionEvent>,
    /// Successful gripper receipt validated against the physical observation.
    pub receipt: VerifiedGripperReceipt,
    /// Whether the complete recorder stream and successful receipt were retained.
    pub stream_complete: bool,
}

/// Evidence-complete non-success result retained for one supervised invocation.
#[derive(Debug, Clone, PartialEq)]
pub struct SupervisedTerminationReceipt {
    /// Stable runtime identity.
    pub runtime_id: RuntimeId,
    /// Equality-only process generation.
    pub generation_id: RuntimeGenerationId,
    /// Worker-created invocation identity.
    pub invocation_id: InvocationId,
    /// Worker-created execution identity.
    pub execution_id: ExecutionId,
    /// Contiguous bounded event evidence copied before acknowledgement.
    pub events: Vec<RetainedExecutionEvent>,
    /// Non-success receipt matched to the final terminal event.
    pub receipt: ExecutionTerminalReceipt,
    /// Whether the complete recorder stream and terminal receipt were retained.
    pub stream_complete: bool,
}

/// Trusted supervised outcome without conflating verification and termination.
#[derive(Debug, Clone, PartialEq)]
pub enum SupervisedInvocationOutcome {
    /// Physical verification completed successfully.
    Verified(Box<SupervisedExecutionReceipt>),
    /// Physical gripper verification completed successfully.
    VerifiedGripper(Box<SupervisedGripperExecutionReceipt>),
    /// The execution reached a recorded non-success terminal state.
    Terminated(Box<SupervisedTerminationReceipt>),
}

impl SupervisedInvocationOutcome {
    /// Returns the worker-created execution identity.
    #[must_use]
    pub const fn execution_id(&self) -> ExecutionId {
        match self {
            Self::Verified(receipt) => receipt.execution_id,
            Self::VerifiedGripper(receipt) => receipt.execution_id,
            Self::Terminated(receipt) => receipt.execution_id,
        }
    }

    /// Returns the retained bounded event stream.
    #[must_use]
    pub fn events(&self) -> &[RetainedExecutionEvent] {
        match self {
            Self::Verified(receipt) => &receipt.events,
            Self::VerifiedGripper(receipt) => &receipt.events,
            Self::Terminated(receipt) => &receipt.events,
        }
    }

    /// Returns whether terminal evidence completed before process loss.
    #[must_use]
    pub const fn stream_complete(&self) -> bool {
        match self {
            Self::Verified(receipt) => receipt.stream_complete,
            Self::VerifiedGripper(receipt) => receipt.stream_complete,
            Self::Terminated(receipt) => receipt.stream_complete,
        }
    }
}

/// Parent-observed worker exit classification without a fabricated physical outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitClass {
    /// Worker completed its graceful drain and exited successfully.
    Clean,
    /// Worker returned a non-zero process exit code.
    ExitCode(i32),
    /// Worker ended without a portable numeric exit code.
    Abnormal,
    /// The private protocol failed validation or I/O.
    ProtocolFailure,
    /// No valid worker control-cycle heartbeat arrived before its deadline.
    HeartbeatTimeout,
    /// Graceful shutdown exceeded its configured deadline.
    GracefulShutdownTimeout,
    /// Supervisor forcibly terminated the child after the deadline.
    ForcedTermination,
    /// A kill or wait operation failed and ownership remains with the monitor.
    SupervisionIndeterminate,
}

pub(super) fn classify_status(status: ExitStatus) -> ExitClass {
    if status.success() {
        ExitClass::Clean
    } else if let Some(code) = status.code() {
        ExitClass::ExitCode(code)
    } else {
        ExitClass::Abnormal
    }
}

pub(super) struct MonitorProgress {
    pub(super) outbound: u64,
    pub(super) inbound: u64,
    pub(super) active: Option<ExecutionId>,
    pub(super) last_event: Option<u64>,
    pub(super) last_ack: Option<u64>,
    pub(super) retained_events: Vec<RetainedExecutionEvent>,
    pub(super) last_worker_heartbeat_cycles: Option<u64>,
    pub(super) complete: bool,
    pub(super) last_correlation: CorrelationId,
}

pub(super) struct MonitorOutcome {
    pub(super) exit_class: ExitClass,
    pub(super) status: Option<ExitStatus>,
    pub(super) progress: MonitorProgress,
}

/// Fixed-size diagnostics for generation endpoint cleanup.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CleanupDiagnostics {
    /// Removing the exact generation socket path failed.
    pub socket_remove_failed: bool,
    /// Removing the exact empty generation directory failed.
    pub runtime_directory_remove_failed: bool,
}

/// Whether exact endpoint cleanup is still pending or has a final result.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CleanupStatus {
    /// The private monitor still owns the child or has not run cleanup yet.
    #[default]
    Pending,
    /// Cleanup ran and the fixed-size diagnostics are final.
    Complete(CleanupDiagnostics),
}

/// Bounded parent-side evidence about one worker generation's loss or exit.
#[derive(Debug, Clone, PartialEq)]
pub struct WorkerLossReceipt {
    /// Stable configured runtime identity.
    pub runtime_id: RuntimeId,
    /// Equality-only spawn generation.
    pub generation_id: RuntimeGenerationId,
    /// Parent monotonic clock identity for local observation timestamps.
    pub parent_clock_id: ClockId,
    /// Parent monotonic nanoseconds when the outcome was observed.
    pub observed_at_nanos: u64,
    /// Exit classification.
    pub exit_class: ExitClass,
    /// Last completely accepted inbound sequence, if any.
    pub last_inbound_sequence: Option<u64>,
    /// Last completely emitted outbound sequence, if any.
    pub last_outbound_sequence: Option<u64>,
    /// Last complete frame correlation, if any.
    pub last_correlation_id: Option<CorrelationId>,
    /// Active execution known to the parent, if any.
    pub active_execution_id: Option<ExecutionId>,
    /// Last completely received worker event sequence.
    pub last_event_sequence: Option<u64>,
    /// Last cumulatively retained and acknowledged event sequence.
    pub last_acknowledged_event_sequence: Option<u64>,
    /// Validated event prefix durably retained by this parent before acknowledgement.
    ///
    /// The vector is bounded by the generation's negotiated event capacity. It never
    /// includes a decoded event from a batch whose cumulative acknowledgement was not
    /// successfully emitted.
    pub retained_events: Vec<RetainedExecutionEvent>,
    /// Latest completed control-cycle count reported by a worker heartbeat.
    pub last_worker_heartbeat_cycles: Option<u64>,
    /// Whether trusted terminal evidence completed before process loss.
    pub event_stream_complete: bool,
    /// Whether the child was observed terminated and reaped.
    pub reaped: bool,
    /// Saturating count of stdout bytes discarded by bounded development capture.
    pub stdout_truncated: u64,
    /// Saturating count of stderr bytes discarded by bounded development capture.
    pub stderr_truncated: u64,
    /// Last stdout bytes retained by development capture (at most 64 KiB).
    /// Raw untrusted diagnostic data, never execution or safety evidence.
    pub stdout_tail: Vec<u8>,
    /// Last stderr bytes retained by development capture (at most 64 KiB).
    /// May start inside a UTF-8 sequence after truncation; preserve the raw bytes.
    pub stderr_tail: Vec<u8>,
    /// stdout drain failure, if any; `Other` also represents a panicked drain.
    pub stdout_read_error: Option<std::io::ErrorKind>,
    /// stderr drain failure, if any; `Other` also represents a panicked drain.
    pub stderr_read_error: Option<std::io::ErrorKind>,
    /// Whether both diagnostic drains reached EOF (or were disabled), with final counts.
    ///
    /// An interim supervision-indeterminate receipt sets this to `false`; its
    /// zero counts must not be interpreted as proof that no bytes were discarded.
    pub diagnostic_counts_complete: bool,
    /// Pending or final fixed-size endpoint cleanup evidence.
    pub cleanup: CleanupStatus,
}
use std::process::ExitStatus;
