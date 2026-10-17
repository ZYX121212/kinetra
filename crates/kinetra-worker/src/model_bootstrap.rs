//! Optional native residency owned by the inference task, never the actuator thread.

#[path = "model_task.rs"]
mod task;
pub(crate) use task::InferenceClient;
pub(super) use task::ModelTask;

use std::{
    error::Error,
    fmt,
    fs::OpenOptions,
    num::NonZeroU16,
    os::unix::fs::OpenOptionsExt,
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

use kinetra_core::{
    ClockId, CorrelationId, ExecutionId, ModelArtifactDigest, ModelBackendId,
    ModelDeploymentFailureReason, ModelDeploymentOutcome, ModelDescriptor, ModelExecutionTargetId,
    ModelFallback, ModelId, ModelLatencyContract, ModelResourceRequirement, ModelRevision,
    ModelRuntimeRequirements, ResourceCapacity, ResourceDescriptor, ResourceGeneration, ResourceId,
    ResourceKind, ResourceOwnerId, ResourceShareMode, RuntimeGenerationId,
};
use kinetra_onnx::{OnnxMotionBackend, OnnxMotionConfig};
use kinetra_platform::process::{
    DeploymentRecordingStatus, DeploymentRecordingTask, LaneCapacity, spawn_deployment_recorder,
};
use kinetra_runtime::{ModelDeploymentManager, ResourceRegistry};

const MODEL: ModelId = ModelId::from_u128(0xf000);
const BACKEND: ModelBackendId = ModelBackendId::from_u128(0xf001);
const TARGET: ModelExecutionTargetId = ModelExecutionTargetId::from_u128(0xf002);
const LIFECYCLE_TIMEOUT: Duration = Duration::from_secs(30);
const RECORDING_TIMEOUT: Duration = Duration::from_secs(2);

/// All three paths are explicit; no native runtime is selected from environment.
#[derive(Clone)]
pub(super) struct Configuration {
    pub(super) runtime_library: PathBuf,
    pub(super) artifact: PathBuf,
    pub(super) recording: PathBuf,
}

pub(super) struct ModelBootstrap {
    manager: ModelDeploymentManager<OnnxMotionBackend, 1, 4>,
    registry: ResourceRegistry<1>,
    recording: DeploymentRecordingTask,
    origin: Instant,
    clock: ClockId,
}

impl ModelBootstrap {
    pub(super) fn start(
        config: &Configuration,
        generation: RuntimeGenerationId,
        origin: Instant,
        clock: ClockId,
    ) -> Result<Self, BootstrapError> {
        if !config.runtime_library.is_absolute()
            || !config.artifact.is_absolute()
            || !config.recording.is_absolute()
        {
            return Err(BootstrapError::InvalidPaths);
        }
        let model = descriptor()?;
        let resource = ModelResourceRequirement::new(
            ResourceId::from_u128(0xf003),
            ResourceGeneration::new(1).expect("pinned nonzero resource generation"),
            ResourceCapacity::new(1).expect("pinned nonzero coordinator capacity"),
        );
        let mut registry = ResourceRegistry::<1>::new().map_err(BootstrapError::contract)?;
        registry
            .register(ResourceDescriptor::new(
                resource.resource_id(),
                ResourceOwnerId::from_u128(0xf004),
                ResourceKind::Compute,
                resource.units(),
                resource.generation(),
                ResourceShareMode::Exclusive,
            ))
            .map_err(BootstrapError::contract)?;
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&config.recording)
            .map_err(BootstrapError::Io)?;
        let (recorder, recording) = spawn_deployment_recorder::<4>(
            file,
            LaneCapacity::new(4).map_err(BootstrapError::contract)?,
            crate::motion::EPISODE,
            generation,
            MODEL,
            resource,
        )
        .map_err(BootstrapError::contract)?;
        let manager = ModelDeploymentManager::new_recorded(MODEL, resource, Box::new(recorder))
            .map_err(BootstrapError::contract)?;
        let mut owner = Self {
            manager,
            registry,
            recording,
            origin,
            clock,
        };
        if let Err(primary) = owner.load(config, &model) {
            return match owner.finish() {
                Ok(()) => Err(primary),
                Err(cleanup) => Err(BootstrapError::Cleanup {
                    primary: Box::new(primary),
                    cleanup: Box::new(cleanup),
                }),
            };
        }
        Ok(owner)
    }

    fn load(
        &mut self,
        config: &Configuration,
        model: &ModelDescriptor,
    ) -> Result<(), BootstrapError> {
        let now = || super::control_timestamp(self.origin, self.clock);
        let until = now()
            .checked_add(LIFECYCLE_TIMEOUT)
            .map_err(BootstrapError::contract)?;
        let backend_config = OnnxMotionConfig::new(
            &config.runtime_library,
            &config.artifact,
            BACKEND,
            TARGET,
            crate::motion::BODY,
            crate::motion::SOURCE,
            "motion_input",
            "motion_output",
            [0.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            1.0e-6,
        )
        .map_err(BootstrapError::contract)?;
        let backend = OnnxMotionBackend::new(backend_config, now(), until)
            .map_err(BootstrapError::contract)?;
        let receipt = self
            .manager
            .load_initial_observed(
                &mut self.registry,
                causal(0xf010)?,
                ExecutionId::from_u128(0xf011),
                4,
                *model,
                backend,
                until,
                until,
                now,
            )
            .map_err(BootstrapError::contract)?;
        require_commit(receipt.outcome())?;
        // Discovery must not claim startup before the load record is durable.
        let deadline = Instant::now() + RECORDING_TIMEOUT;
        while self.recording.persisted_receipts() < 1 {
            if self.recording.status() == DeploymentRecordingStatus::Failed {
                return Err(BootstrapError::RecordingFailed);
            }
            if Instant::now() >= deadline {
                return Err(BootstrapError::RecordingTimeout);
            }
            thread::sleep(Duration::from_millis(1));
        }
        if !self
            .manager
            .active_runner()
            .is_some_and(|runner| runner.is_ready_at(now()))
        {
            return Err(BootstrapError::NotReady);
        }
        Ok(())
    }

    /// Called only after control has stopped; native calls are not preemptible.
    pub(super) fn finish(mut self) -> Result<(), BootstrapError> {
        let now = || super::control_timestamp(self.origin, self.clock);
        if self.manager.active_descriptor().is_some() {
            let until = now()
                .checked_add(LIFECYCLE_TIMEOUT)
                .map_err(BootstrapError::contract)?;
            let receipt = self
                .manager
                .unload_active_observed(
                    &mut self.registry,
                    causal(0xf020)?,
                    ExecutionId::from_u128(0xf021),
                    4,
                    until,
                    now,
                )
                .map_err(BootstrapError::contract)?;
            require_commit(receipt.outcome())?;
        }
        if self.manager.pending_candidate_descriptor().is_some() {
            let until = now()
                .checked_add(LIFECYCLE_TIMEOUT)
                .map_err(BootstrapError::contract)?;
            let receipt = self
                .manager
                .retry_candidate_cleanup_observed(
                    &mut self.registry,
                    causal(0xf030)?,
                    ExecutionId::from_u128(0xf031),
                    4,
                    until,
                    now,
                )
                .map_err(BootstrapError::contract)?;
            require_commit(receipt.outcome())?;
        }
        self.manager
            .finish_recording()
            .map_err(BootstrapError::contract)?;
        let deadline = Instant::now() + RECORDING_TIMEOUT;
        loop {
            if self
                .recording
                .try_join()
                .map_err(BootstrapError::contract)?
                .is_some()
            {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(BootstrapError::RecordingTimeout);
            }
            thread::sleep(Duration::from_millis(1));
        }
    }
}

fn causal(value: u128) -> Result<CorrelationId, BootstrapError> {
    CorrelationId::new(value).ok_or(BootstrapError::Identity)
}

fn require_commit(outcome: ModelDeploymentOutcome) -> Result<(), BootstrapError> {
    match outcome {
        ModelDeploymentOutcome::Committed => Ok(()),
        ModelDeploymentOutcome::Rejected(reason) => Err(BootstrapError::Rejected(reason)),
    }
}

pub(super) fn descriptor() -> Result<ModelDescriptor, BootstrapError> {
    ModelDescriptor::new(
        MODEL,
        ModelRevision::new(1).map_err(BootstrapError::contract)?,
        ModelArtifactDigest::from_bytes([
            0x12, 0xaa, 0xef, 0xeb, 0x37, 0x3a, 0x15, 0xa2, 0x3d, 0xcb, 0xff, 0x24, 0xf2, 0xdc,
            0xdb, 0xdc, 0x37, 0xbe, 0x0f, 0x3b, 0x65, 0xea, 0xb6, 0x51, 0xb9, 0x05, 0x80, 0x85,
            0xe8, 0x3d, 0x47, 0xb4,
        ]),
        BACKEND,
        kinetra_core::PolicyId::from_u128(0xf005),
        24,
        12,
        1,
        ModelLatencyContract::new(Duration::from_millis(5)).map_err(BootstrapError::contract)?,
        ModelRuntimeRequirements::new(
            NonZeroU16::new(1).expect("pinned nonzero thread count"),
            16 * 1024 * 1024,
            TARGET,
        )
        .map_err(BootstrapError::contract)?,
        ModelFallback::new(crate::motion::POLICY),
    )
    .map_err(BootstrapError::contract)
}

#[derive(Debug)]
pub(crate) enum BootstrapError {
    Identity,
    NotReady,
    InvalidPaths,
    Io(std::io::Error),
    Contract(Box<dyn Error + Send + Sync>),
    Rejected(ModelDeploymentFailureReason),
    RecordingFailed,
    RecordingTimeout,
    StartupTimeout,
    ThreadPanicked,
    ClientTransferred,
    Exchange(kinetra_platform::process::ExchangeError),
    Cleanup {
        primary: Box<Self>,
        cleanup: Box<Self>,
    },
}
impl BootstrapError {
    fn contract(error: impl Error + Send + Sync + 'static) -> Self {
        Self::Contract(Box::new(error))
    }
}
impl fmt::Display for BootstrapError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Identity => formatter.write_str("model bootstrap identity is zero"),
            Self::NotReady => formatter.write_str("model readiness expired before discovery"),
            Self::InvalidPaths => formatter.write_str("model bootstrap requires absolute paths"),
            Self::Io(error) => write!(formatter, "model task/bootstrap I/O: {error}"),
            Self::Contract(error) => write!(formatter, "model bootstrap contract: {error}"),
            Self::Rejected(reason) => write!(formatter, "model bootstrap rejected: {reason:?}"),
            Self::RecordingFailed => formatter.write_str("model startup recording failed"),
            Self::RecordingTimeout => formatter.write_str("model recording deadline exceeded"),
            Self::StartupTimeout => formatter
                .write_str("model task startup deadline exceeded; native work is not preemptible"),
            Self::ThreadPanicked => {
                formatter.write_str("model task panicked; clean unload is unconfirmed")
            }
            Self::ClientTransferred => formatter.write_str("model client was already transferred"),
            Self::Exchange(error) => write!(formatter, "model task: {error}"),
            Self::Cleanup { primary, cleanup } => {
                write!(formatter, "{primary}; cleanup: {cleanup}")
            }
        }
    }
}
impl Error for BootstrapError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Contract(error) => Some(error.as_ref()),
            Self::Exchange(error) => Some(error),
            Self::Cleanup { primary, .. } => Some(primary.as_ref()),
            _ => None,
        }
    }
}
