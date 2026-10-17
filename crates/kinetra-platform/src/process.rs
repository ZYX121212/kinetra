//! Process-boundary contracts and implementation.

mod config;
mod deployment_recording;
pub use deployment_recording::{
    DeploymentRecorder, DeploymentRecordingError, DeploymentRecordingStatus,
    DeploymentRecordingSubmitError, DeploymentRecordingTask, spawn_deployment_recorder,
};
mod memory_recording;
pub use memory_recording::{
    MEMORY_IO_MAX_WAIT, MEMORY_IO_SLOTS, MEMORY_IO_SOURCE_SLOTS, MemoryArchiveStore,
    MemoryIoBudget, MemoryIoConfig, MemoryIoError, MemoryIoId, MemoryIoOpen, MemoryIoOperation,
    MemoryIoPoll, MemoryIoReceipt, MemoryIoService, MemoryIoSource, MemoryIoSubmitError,
    MemoryIoTask, MemoryIoValue, MemoryStoreCommit, MemoryStoreError, spawn_memory_io,
};
mod episode_recording;
pub use episode_recording::{
    EpisodeRecorder, EpisodeRecordingError, EpisodeRecordingStatus, EpisodeRecordingSubmitError,
    EpisodeRecordingTask, spawn_episode_recorder,
};
mod endpoint;
mod evidence;
mod exchange;
mod identity;
mod lane;
mod reader;
mod reaper;
mod session;
mod state;
mod supervisor;
mod validation;
mod visual;
pub use validation::{
    TerminalEvidenceRejection, TerminalEvidenceRejectionStage, VerifiedEvidenceRejection,
    WorldEvidenceAccumulator, WorldEvidenceExpectation, WorldEvidenceRejection,
    WorldPreparedEvidence, WorldReceiptField, WorldReceiptRejection, WorldSessionBatchRetention,
    WorldSessionCallExpectation, WorldSessionEvidenceExpectation, WorldSessionEvidenceReceiver,
    WorldSessionOutcomeBatchRetention, WorldSessionOutcomeEvidenceReceiver,
    WorldSessionOutcomeReceipt, WorldSessionReceivedBatch, WorldSessionReceivedOutcomeBatch,
    WorldSessionReceivedTerminalBatch, WorldSessionReceiverRejection, WorldSessionStopCause,
    WorldSessionStopPolicy, WorldSessionTerminalBatchRetention,
    WorldSessionTerminalEvidenceReceiver, validate_recording_failure_motion_evidence,
    validate_terminal_world_session_evidence, validate_verified_motion_evidence,
    validate_verified_world_evidence, validate_verified_world_session_evidence,
    validate_watchdog_motion_evidence,
};
pub use visual::{VisualAgentDiscovery, VisualSimulationLaunch};

pub use config::{DiagnosticMode, ProcessConfig, ProcessConfigError, SocketPath, WorkerArguments};
pub use endpoint::{
    WorkerClockIds, WorkerEndpointConfig, WorkerEndpointError, run_worker_endpoint,
};
pub use evidence::{
    CleanupDiagnostics, CleanupStatus, ExitClass, RetainedExecutionEvent,
    SupervisedExecutionReceipt, SupervisedGripperExecutionReceipt, SupervisedInvocationOutcome,
    SupervisedTerminationReceipt, WorkerLossReceipt,
};
pub use exchange::{ExchangeError, SingleFlightClient, SingleFlightWorker, single_flight};
pub use identity::{FreshProcessIdentity, IdentityError, IdentitySource, OsIdentitySource};
pub use lane::{
    LaneCapacity, LaneCapacityError, LaneConsumer, LaneProducer, LanePushError, MAX_LANE_CAPACITY,
    bounded_lane,
};
pub use session::{
    CancellationRequestError, CapabilitySnapshot, GripperCancellationHandle, InvocationError,
    MoveCancellationHandle, PendingAgentWorld, PendingGripper, PendingMove, PendingWorld,
    SpawnError, SupervisedAgentWorldOutcome, WorkerSession,
};
pub use state::{GenerationLifecycle, LifecycleError};
pub use supervisor::Supervisor;
