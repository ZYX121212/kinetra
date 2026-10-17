//! Non-actuating startup qualification on an exclusively owned model thread.
//!
//! The model-only check publishes no World state. The explicit frozen-file check
//! prepares a private World and stopped simulation owner, without motion authority.
//! Historical replay calibration is configuration, not fresh camera calibration.
use kinetra_core::{ModelBackendFailure, ModelDescriptor};
use kinetra_onnx::{
    OnnxVisionConfig, OnnxVisionKnownAnswer, OnnxVisionProbabilities, VisionInputRoles,
};
use kinetra_protocol::{VisualReplayTrustData, read_visual_replay_trust};
use std::{
    error::Error,
    fmt,
    fs::File,
    path::PathBuf,
    time::{Duration, Instant},
};

#[path = "vision_model.rs"]
mod managed_model;

#[path = "vision_resources.rs"]
mod resources;

#[path = "vision_recording.rs"]
mod recording;
pub(crate) use recording::VisionResponse;
pub(crate) use task::VisionRequest;
#[path = "vision_task.rs"]
pub(super) mod task;
#[cfg(test)]
#[path = "vision_tests.rs"]
mod tests;

pub(super) const STARTUP_TIMEOUT: Duration = Duration::from_secs(30);
const KNOWN_RGB: &[u8; 12288] =
    include_bytes!("../../kinetra-onnx/resources/visual_landmark_v1/validation_00.rgb");
const KNOWN_OUTPUT: &[u8; 16384] =
    include_bytes!("../../kinetra-onnx/resources/visual_landmark_v1/known_probabilities.f32le");

/// Explicit model/input qualification paths; not a live execution configuration.
#[derive(Debug)]
pub(super) struct Configuration {
    trust: PathBuf,
    library: PathBuf,
    artifact: PathBuf,
    recording: Option<PathBuf>,
}
impl Configuration {
    fn parse(mut arguments: impl Iterator<Item = String>) -> Result<Self, BootstrapError> {
        let mut path = || {
            arguments
                .next()
                .map(PathBuf::from)
                .ok_or(BootstrapError::Arguments)
        };
        let config = Self {
            trust: path()?,
            library: path()?,
            artifact: path()?,
            recording: None,
        };
        if arguments.next().is_some()
            || [&config.trust, &config.library, &config.artifact]
                .into_iter()
                .any(|p| !p.is_absolute())
        {
            return Err(BootstrapError::Arguments);
        }
        Ok(config)
    }
}

/// Called from application startup only, before any actuator owner exists.
pub(crate) fn check(arguments: impl Iterator<Item = String>) -> Result<(), BootstrapError> {
    task::check(Configuration::parse(arguments)?)
}

/// Finite simulation input and durable World preparation; no motion authority.
pub(crate) fn check_file(arguments: impl Iterator<Item = String>) -> Result<(), BootstrapError> {
    task::file::check(arguments, task::file::FileMode::Check)
}

/// Explicit finite local simulation run; success requires retained physical Stop.
pub(crate) fn run_file(arguments: impl Iterator<Item = String>) -> Result<(), BootstrapError> {
    task::file::check(arguments, task::file::FileMode::Run)
}

#[path = "vision_endpoint.rs"]
mod endpoint;
/// Explicit private finite visual session; never shares the coordinate endpoint.
pub(crate) fn run_session(arguments: impl Iterator<Item = String>) -> Result<(), BootstrapError> {
    endpoint::run(arguments, endpoint::EvidenceDelivery::Local)
}

/// Explicit stopped-owner evidence delivery; success requires exact final ACK.
pub(crate) fn run_stream_session(
    arguments: impl Iterator<Item = String>,
) -> Result<(), BootstrapError> {
    endpoint::run(arguments, endpoint::EvidenceDelivery::Acknowledged)
}

/// Explicit public SDK startup and acknowledged original physical evidence.
pub(crate) fn run_agent_session(
    arguments: impl Iterator<Item = String>,
) -> Result<(), BootstrapError> {
    endpoint::run(arguments, endpoint::EvidenceDelivery::AgentAcknowledged)
}

fn read_profile(reader: &mut impl std::io::Read) -> Result<VisualReplayTrustData, BootstrapError> {
    let data = read_visual_replay_trust(reader).map_err(BootstrapError::contract)?;
    let visual = data.visual;
    let model = visual.model;
    let requirements = model.requirements();
    resources::ResidencyOwner::validate(requirements)?;
    if [
        data.owner.as_u128(),
        data.control_frame.as_u128(),
        visual.entity.as_u128(),
        visual.producer.as_u128(),
        model.model_id().as_u128(),
        model.backend_id().as_u128(),
        model.policy_id().as_u128(),
        model.fallback().policy_id().as_u128(),
        requirements.execution_target_id().as_u128(),
    ]
    .contains(&0)
        || requirements.cpu_threads().get() != 1
        || model.artifact_digest().as_bytes().iter().all(|b| *b == 0)
        || [
            requirements.cpu_resource(),
            requirements.memory_resource(),
            requirements.execution_resource(),
        ]
        .into_iter()
        .flatten()
        .any(|r| r.resource_id().as_u128() == 0)
    {
        return Err(BootstrapError::Configuration);
    }
    VisionInputRoles::new(
        visual.fields[0],
        visual.fields[1],
        visual.camera_source,
        visual.calibration.spec().source,
        visual.preparer_source,
    )
    .map_err(BootstrapError::contract)?;
    if visual.calibration.spec().target_frame != data.control_frame {
        return Err(BootstrapError::Configuration);
    }
    let [position, heading, linear, yaw] = data.verification_tolerances;
    kinetra_runtime::MotionVerificationConfig::new(position, heading, linear, yaw)
        .map_err(BootstrapError::contract)?;
    Ok(data)
}

fn known_answer() -> Result<OnnxVisionKnownAnswer, BootstrapError> {
    let probabilities = std::array::from_fn(|i| {
        let offset = i * 4;
        f32::from_le_bytes([
            KNOWN_OUTPUT[offset],
            KNOWN_OUTPUT[offset + 1],
            KNOWN_OUTPUT[offset + 2],
            KNOWN_OUTPUT[offset + 3],
        ])
    });
    OnnxVisionKnownAnswer::new(
        *KNOWN_RGB,
        OnnxVisionProbabilities::new(probabilities).map_err(BootstrapError::Native)?,
        1e-5,
    )
    .map_err(BootstrapError::contract)
}

fn start_on_model_thread<R: kinetra_onnx::OnnxVisionReader>(
    config: Configuration,
    reader: R,
    origin: Instant,
    clock: kinetra_core::ClockId,
) -> Result<VisionSession<R>, BootstrapError> {
    // Validate bounded independent trust before touching the model/library.
    let trust = read_profile(&mut File::open(&config.trust).map_err(BootstrapError::Io)?)?;
    let residency = resources::ResidencyOwner::acquire(
        trust.visual.model.requirements(),
        crate::app::control_timestamp(origin, clock),
    )?;
    let recording = recording::VisionStore::create(config.recording.as_deref())?;
    let model = trust.visual.model;
    let roles = VisionInputRoles::new(
        trust.visual.fields[0],
        trust.visual.fields[1],
        trust.visual.camera_source,
        trust.visual.calibration.spec().source,
        trust.visual.preparer_source,
    )
    .map_err(BootstrapError::contract)?;
    let decoder = kinetra_onnx::OnnxVisionLandmarkDecoder::new(
        model.model_id(),
        model.revision(),
        trust.visual.entity,
        trust.visual.producer,
        roles,
        trust.visual.calibration,
    )
    .map_err(BootstrapError::contract)?;
    let known = known_answer()?;
    let backend_config = OnnxVisionConfig::new(
        config.library,
        config.artifact,
        model.backend_id(),
        model.requirements().execution_target_id(),
        trust.visual.producer,
        known,
    )
    .map_err(BootstrapError::contract)?;
    let native = managed_model::VisionModel::start(
        backend_config,
        reader,
        &model,
        trust.generation,
        recording.as_ref().map(recording::VisionStore::directory),
        origin,
        clock,
    )?;
    let ready_at = crate::app::control_timestamp(origin, clock);
    Ok(VisionSession {
        native,
        residency,
        trust,
        recording,
        model,
        roles,
        calibration: trust.visual.calibration,
        decoder,
        origin,
        clock,
        ready_at,
    })
}

struct VisionSession<R> {
    native: managed_model::VisionModel<R>,
    residency: resources::ResidencyOwner,
    trust: VisualReplayTrustData,
    recording: Option<recording::VisionStore>,
    model: ModelDescriptor,
    roles: VisionInputRoles,
    calibration: kinetra_core::PlanarImageCalibration,
    decoder: kinetra_onnx::OnnxVisionLandmarkDecoder,
    origin: Instant,
    clock: kinetra_core::ClockId,
    ready_at: kinetra_core::Timestamp,
}
impl<R> VisionSession<R> {
    fn now(&self) -> kinetra_core::Timestamp {
        crate::app::control_timestamp(self.origin, self.clock)
    }
    fn finish(self) -> Result<(), BootstrapError>
    where
        R: kinetra_onnx::OnnxVisionReader,
    {
        self.native.finish()?;
        self.residency.release()
    }
}

#[derive(Debug)]
pub(crate) enum BootstrapError {
    Arguments,
    FileArguments,
    SessionArguments,
    FileTimeout,
    FileEvidence,
    WorldCandidate(recording::VisionRunFailure),
    Configuration,
    DeploymentRejected(kinetra_core::ModelDeploymentFailureReason),
    ResidencyBudget {
        declared_threads: u16,
        declared_memory_bytes: u64,
    },
    ResidencyExpired,
    Io(std::io::Error),
    Contract(Box<dyn Error + Send + Sync>),
    Native(ModelBackendFailure),
    Deadline,
    ThreadPanicked,
    Disconnected,
    RecordingCapacity,
    RecordingState,
    ClientTransferred,
    ShutdownTimeout,
    Exchange(kinetra_platform::process::ExchangeError),
    TerminalEvidence {
        execution: Box<Self>,
        rejection: Box<Self>,
    },
    Cleanup {
        primary: Box<Self>,
        cleanup: Box<Self>,
    },
}
impl BootstrapError {
    pub(crate) fn contract(error: impl Error + Send + Sync + 'static) -> Self {
        Self::Contract(Box::new(error))
    }
}
impl fmt::Display for BootstrapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Arguments => f.write_str("--vision-check requires exactly three absolute paths: trust, runtime library, model"),
            Self::SessionArguments => f.write_str("visual session requires five absolute file paths, an absolute private socket and a fresh 32-digit generation ID"),
            Self::FileArguments => f.write_str("--vision-sim-file-check requires five absolute paths: trust template, runtime library, model, frozen RGB, new recording directory"),
            Self::FileTimeout => f.write_str("visual file response timed out; containing process must retire the native task"),
            Self::WorldCandidate(cause) => write!(f, "visual World candidate rejected: {cause:?}"),
            Self::FileEvidence => f.write_str("visual file evidence is incomplete or differs from retained native data"),
            Self::ResidencyBudget { declared_threads, declared_memory_bytes } => write!(f,
                "visual residency declaration exceeds independent budget (1 CPU thread, 32 MiB model plus 1 MiB owned storage): threads={declared_threads} memory={declared_memory_bytes}"),
            Self::ResidencyExpired => f.write_str("visual residency authorization expired; occupancy remains held until native retirement"),
            Self::DeploymentRejected(reason) => write!(f, "visual model deployment rejected: {reason:?}"),
            Self::Configuration => f.write_str("visual startup profile has invalid identities, frame or CPU contract"),
            Self::Io(e) => write!(f, "visual startup I/O: {e}"),
            Self::Contract(e) => write!(f, "visual startup contract: {e}"),
            Self::Native(e) => write!(f, "visual native startup: {e}"),
            Self::Deadline => f.write_str("visual startup timed out; native cleanup is unconfirmed"),
            Self::ThreadPanicked => f.write_str("visual model thread panicked; cleanup is unconfirmed"),
            Self::RecordingState => f.write_str("visual recording has no pending handoff"),
            Self::RecordingCapacity => f.write_str("visual recording exhausted its bounded reserved slot"),
            Self::ClientTransferred => f.write_str("visual client was already transferred"),
            Self::ShutdownTimeout => f.write_str("visual model shutdown timed out; native cleanup is unconfirmed"),
            Self::Exchange(e) => write!(f, "visual model exchange: {e}"),
            Self::Disconnected => f.write_str("visual model thread lost its result"),
            Self::TerminalEvidence { execution, rejection } => write!(f,
                "{execution}; terminal evidence rejected: {rejection}"),
            Self::Cleanup { primary, cleanup } => write!(f, "{primary}; cleanup: {cleanup}"),
        }
    }
}
impl Error for BootstrapError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            Self::Contract(e) => Some(e.as_ref()),
            Self::Native(e) => Some(e),
            Self::Exchange(e) => Some(e),
            Self::TerminalEvidence { execution, .. } => Some(execution.as_ref()),
            Self::Cleanup { primary, .. } => Some(primary.as_ref()),
            _ => None,
        }
    }
}

#[path = "vision_preparation.rs"]
mod preparation;

#[path = "vision_replay.rs"]
mod replay;
pub(crate) use replay::replay_files;
