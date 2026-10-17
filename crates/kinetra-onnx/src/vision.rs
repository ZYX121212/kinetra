//! Fixed CPU RGB-marker inference; no native session or actuator escapes.
use crate::{OnnxVisionPayload, OnnxVisionPayloadError, OnnxVisionReader};
use kinetra_core::{
    BoundModelStateInput, HealthStatus, InferenceId, ModelBackendFailure, ModelBackendFailureCode,
    ModelBackendId, ModelDescriptor, ModelExecutionTargetId, ModelHealth, ModelInferenceBackend,
    ModelStateInferenceBackend, ModelValidationEvidence, MotionAction, MotionModelInput,
    StateSourceId, StateVersion, Timestamp,
};
use ort::{
    execution_providers::CPUExecutionProvider,
    session::{Session, builder::GraphOptimizationLevel, run_options::RunOptions},
    tensor::TensorElementType,
    value::{TensorRef, ValueType},
};
use sha2::{Digest, Sha256};
use std::{
    error::Error,
    fmt,
    fs::File,
    io::Read,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

/// Maximum immutable ONNX artifact bytes accepted by this fixed task.
pub const MAX_VISION_ARTIFACT_BYTES: u64 = 1024 * 1024;
const INPUT_VALUES: usize = 12288;
/// Number of probabilities in the fixed 64-by-64 visual output.
pub const LANDMARK_PROBABILITY_PIXELS: usize = 4096;
const INPUT_SHAPE: [i64; 4] = [1, 3, 64, 64];
const OUTPUT_SHAPE: [i64; 4] = [1, 1, 64, 64];

/// Fixed finite per-pixel foreground probabilities; no coordinates are inferred.
#[derive(Debug, Clone, PartialEq)]
pub struct OnnxVisionProbabilities {
    values: [f32; LANDMARK_PROBABILITY_PIXELS],
}
impl OnnxVisionProbabilities {
    /// Creates an output containing only finite probabilities in `[0,1]`.
    /// # Errors
    /// Rejects malformed native values as `InvalidOutput`.
    pub fn new(values: [f32; LANDMARK_PROBABILITY_PIXELS]) -> Result<Self, ModelBackendFailure> {
        if values
            .iter()
            .any(|v| !v.is_finite() || !(0.0..=1.0).contains(v))
        {
            return Err(failure(ModelBackendFailureCode::InvalidOutput));
        }
        Ok(Self { values })
    }
    /// Computes SHA-256 over the exact 16,384 row-major little-endian f32 bytes.
    /// The digest detects substitution/corruption; it grants no provenance or authority.
    #[must_use]
    pub fn digest(&self) -> kinetra_core::BulkDataDigest {
        let mut hasher = Sha256::new();
        for value in self.values {
            hasher.update(value.to_le_bytes());
        }
        kinetra_core::BulkDataDigest::from_bytes(hasher.finalize().into())
    }
    /// Writes/flushes the exact raw probability tensor outside control.
    /// # Errors
    /// Preserves writer/flush failure. Partial output may remain; caller owns sync.
    pub fn write_to(&self, writer: &mut impl std::io::Write) -> Result<(), OnnxVisionOutputError> {
        let mut bytes = [0; LANDMARK_PROBABILITY_PIXELS * 4];
        for (value, destination) in self.values.iter().zip(bytes.chunks_exact_mut(4)) {
            destination.copy_from_slice(&value.to_le_bytes());
        }
        writer
            .write_all(&bytes)
            .and_then(|()| writer.flush())
            .map_err(OnnxVisionOutputError::Io)
    }
    /// Reads fixed raw probabilities against an independently retained expected digest.
    /// Reads exactly 16,384 bytes plus one oversize probe before any output exists.
    /// Call outside control; this does not prove association to an episode/model.
    /// # Errors
    /// Rejects short/oversized/corrupt bytes, invalid probabilities or I/O.
    pub fn read_from(
        reader: &mut impl std::io::Read,
        expected: kinetra_core::BulkDataDigest,
    ) -> Result<Self, OnnxVisionOutputError> {
        let mut bytes = [0; LANDMARK_PROBABILITY_PIXELS * 4];
        reader
            .read_exact(&mut bytes)
            .map_err(OnnxVisionOutputError::Io)?;
        let mut probe = [0];
        if reader.read(&mut probe).map_err(OnnxVisionOutputError::Io)? != 0 {
            return Err(OnnxVisionOutputError::TrailingData);
        }
        if Sha256::digest(bytes).as_slice() != expected.as_bytes() {
            return Err(OnnxVisionOutputError::DigestMismatch);
        }
        let mut values = [0.0; LANDMARK_PROBABILITY_PIXELS];
        for (value, raw) in values.iter_mut().zip(bytes.chunks_exact(4)) {
            *value = f32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]);
        }
        Self::new(values).map_err(OnnxVisionOutputError::InvalidOutput)
    }
    /// Compares all original and rerun f32 bit patterns without accepting a projection alone.
    /// # Errors
    /// Returns `RerunMismatch` for any changed pixel, including signed zero.
    pub fn verify_exact(&self, rerun: &Self) -> Result<(), OnnxVisionOutputError> {
        if self
            .values
            .iter()
            .zip(&rerun.values)
            .any(|(a, b)| a.to_bits() != b.to_bits())
        {
            return Err(OnnxVisionOutputError::RerunMismatch);
        }
        Ok(())
    }
    /// Borrows row-major foreground probabilities without copying pixels.
    #[must_use]
    pub const fn values(&self) -> &[f32; LANDMARK_PROBABILITY_PIXELS] {
        &self.values
    }
}

/// Failure of fixed raw probability retention; no model/device is executed.
#[derive(Debug)]
pub enum OnnxVisionOutputError {
    /// At least one full rerun output pixel differs from its retained bit pattern.
    RerunMismatch,
    /// Caller-owned raw stream read/write/flush failure.
    Io(std::io::Error),
    /// Extra bytes follow the fixed output tensor.
    TrailingData,
    /// Raw bytes differ from the separately retained expected SHA-256.
    DigestMismatch,
    /// Finite [0,1] output validation failed despite a coherent digest.
    InvalidOutput(ModelBackendFailure),
}
impl fmt::Display for OnnxVisionOutputError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::RerunMismatch => {
                f.write_str("visual output rerun differs from retained probabilities")
            }
            Self::Io(e) => write!(f, "visual output I/O: {e}"),
            Self::TrailingData => f.write_str("visual output has trailing data"),
            Self::DigestMismatch => f.write_str("visual output digest mismatch"),
            Self::InvalidOutput(e) => write!(f, "invalid visual output: {e}"),
        }
    }
}
impl Error for OnnxVisionOutputError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            Self::InvalidOutput(e) => Some(e),
            _ => None,
        }
    }
}

/// Frozen known image/output pair independent of live camera acquisition.
#[derive(Clone, PartialEq)]
pub struct OnnxVisionKnownAnswer {
    rgb: [u8; INPUT_VALUES],
    probabilities: OnnxVisionProbabilities,
    tolerance: f32,
}
impl fmt::Debug for OnnxVisionKnownAnswer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OnnxVisionKnownAnswer")
            .field("pixels", &LANDMARK_PROBABILITY_PIXELS)
            .field("tolerance", &self.tolerance)
            .finish_non_exhaustive()
    }
}
impl OnnxVisionKnownAnswer {
    /// Freezes a complete RGB8 known image and validated probability map.
    /// # Errors
    /// Rejects non-finite/negative tolerance or tolerance greater than `0.001`.
    pub fn new(
        rgb: [u8; INPUT_VALUES],
        probabilities: OnnxVisionProbabilities,
        tolerance: f32,
    ) -> Result<Self, OnnxVisionConfigError> {
        if !tolerance.is_finite() || !(0.0..=0.001).contains(&tolerance) {
            return Err(OnnxVisionConfigError::KnownAnswerTolerance);
        }
        Ok(Self {
            rgb,
            probabilities,
            tolerance,
        })
    }
}

/// Immutable fixed-task CPU configuration and complete known-answer contract.
#[derive(Debug, Clone, PartialEq)]
pub struct OnnxVisionConfig {
    runtime_library: PathBuf,
    artifact: PathBuf,
    backend: ModelBackendId,
    target: ModelExecutionTargetId,
    health_source: StateSourceId,
    known: Box<OnnxVisionKnownAnswer>,
}
impl OnnxVisionConfig {
    /// Creates an unloaded configuration; this does not read files or load native code.
    /// # Errors
    /// Rejects empty paths or zero configured backend/target/health identities.
    pub fn new(
        runtime_library: impl Into<PathBuf>,
        artifact: impl Into<PathBuf>,
        backend: ModelBackendId,
        target: ModelExecutionTargetId,
        health_source: StateSourceId,
        known: OnnxVisionKnownAnswer,
    ) -> Result<Self, OnnxVisionConfigError> {
        let runtime_library = runtime_library.into();
        let artifact = artifact.into();
        if runtime_library.as_os_str().is_empty() || artifact.as_os_str().is_empty() {
            return Err(OnnxVisionConfigError::EmptyPath);
        }
        if backend.as_u128() == 0 || target.as_u128() == 0 || health_source.as_u128() == 0 {
            return Err(OnnxVisionConfigError::MissingIdentity);
        }
        Ok(Self {
            runtime_library,
            artifact,
            backend,
            target,
            health_source,
            known: Box::new(known),
        })
    }
}
/// Configuration rejection before native loading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnnxVisionConfigError {
    /// Runtime/model path is empty.
    EmptyPath,
    /// Backend/CPU-target/health source identity is zero.
    MissingIdentity,
    /// Known-answer tolerance is outside the supported finite range.
    KnownAnswerTolerance,
}
impl fmt::Display for OnnxVisionConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid ONNX vision config: {self:?}")
    }
}
impl Error for OnnxVisionConfigError {}

/// Best-effort native termination plus a latched rejection for this load generation.
///
/// Cancellation observed by the worker rejects output even if a short native run
/// completed. Reload is required before accepting new runs. An old
/// handle never changes a later load generation's cancellation state.
#[derive(Clone)]
pub struct OnnxVisionCancellationHandle {
    options: Arc<RunOptions>,
    cancelled: Arc<AtomicBool>,
}
impl fmt::Debug for OnnxVisionCancellationHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OnnxVisionCancellationHandle")
            .field("cancelled", &self.cancelled.load(Ordering::Acquire))
            .finish_non_exhaustive()
    }
}
impl OnnxVisionCancellationHandle {
    /// Latches cancellation before requesting native run termination.
    /// # Errors
    /// Returns `Cancellation` if native termination failed; the rejection latch remains set.
    pub fn cancel(&self) -> Result<(), ModelBackendFailure> {
        self.cancelled.store(true, Ordering::Release);
        self.options
            .terminate()
            .map_err(|_| failure(ModelBackendFailureCode::Cancellation))
    }
}

/// One separately validated CPU image session with constructor-preallocated scratch.
///
/// All file loading, bulk reading, normalization, native inference and unloading
/// belong on a model/deployment worker. Native allocation/scheduling is not hard
/// real-time qualified. The motion `infer` interface always rejects this task.
pub struct OnnxVisionBackend<R> {
    config: OnnxVisionConfig,
    reader: R,
    descriptor: Option<ModelDescriptor>,
    health: ModelHealth,
    validated: bool,
    session: Option<Session>,
    cancellation: Option<OnnxVisionCancellationHandle>,
    image_bytes: Box<[u8; INPUT_VALUES]>,
    tensor_bytes: Box<[u8; 49152]>,
    input_values: Box<[f32; INPUT_VALUES]>,
}
impl<R> OnnxVisionBackend<R> {
    /// Creates an unloaded backend and finite scratch buffers, without native loading.
    /// # Errors
    /// Rejects invalid initial health evidence.
    pub fn new(
        config: OnnxVisionConfig,
        reader: R,
        created_at: Timestamp,
        initial_valid_until: Timestamp,
    ) -> Result<Self, ModelBackendFailure> {
        let health = ModelHealth::new(
            1,
            HealthStatus::Unknown,
            config.health_source,
            StateVersion::new(0),
            created_at,
            initial_valid_until,
        )
        .map_err(|_| failure(ModelBackendFailureCode::ArtifactLoad))?;
        Ok(Self {
            config,
            reader,
            descriptor: None,
            health,
            validated: false,
            session: None,
            cancellation: None,
            image_bytes: Box::new([0; INPUT_VALUES]),
            tensor_bytes: vec![0; 49152]
                .into_boxed_slice()
                .try_into()
                .map_err(|_| failure(ModelBackendFailureCode::ArtifactLoad))?,
            input_values: vec![0.0; INPUT_VALUES]
                .into_boxed_slice()
                .try_into()
                .map_err(|_| failure(ModelBackendFailureCode::ArtifactLoad))?,
        })
    }
    /// Returns the loaded generation's cancellation handle, if any.
    #[must_use]
    pub fn cancellation_handle(&self) -> Option<OnnxVisionCancellationHandle> {
        self.cancellation.clone()
    }
    /// Borrows the adapter's configured data-plane reader.
    #[must_use]
    pub const fn reader(&self) -> &R {
        &self.reader
    }
    /// Mutably borrows the adapter's reader on its owning model worker.
    #[must_use]
    pub const fn reader_mut(&mut self) -> &mut R {
        &mut self.reader
    }

    fn run(&mut self) -> Result<OnnxVisionProbabilities, ModelBackendFailure> {
        let cancellation = self
            .cancellation
            .as_ref()
            .ok_or_else(|| failure(ModelBackendFailureCode::ArtifactLoad))?;
        if cancellation.cancelled.load(Ordering::Acquire) {
            return Err(failure(ModelBackendFailureCode::Cancellation));
        }
        cancellation
            .options
            .unterminate()
            .map_err(|_| failure(ModelBackendFailureCode::Inference))?;
        if cancellation.cancelled.load(Ordering::Acquire) {
            return Err(failure(ModelBackendFailureCode::Cancellation));
        }
        let tensor = TensorRef::from_array_view(([1_usize, 3, 64, 64], &self.input_values[..]))
            .map_err(|_| failure(ModelBackendFailureCode::Inference))?;
        let session = self
            .session
            .as_mut()
            .ok_or_else(|| failure(ModelBackendFailureCode::ArtifactLoad))?;
        let outputs = session
            .run_with_options(ort::inputs![tensor], cancellation.options.as_ref())
            .map_err(|_| {
                failure(if cancellation.cancelled.load(Ordering::Acquire) {
                    ModelBackendFailureCode::Cancellation
                } else {
                    ModelBackendFailureCode::Inference
                })
            })?;
        if cancellation.cancelled.load(Ordering::Acquire) {
            return Err(failure(ModelBackendFailureCode::Cancellation));
        }
        let output = outputs
            .get("landmark_probabilities")
            .ok_or_else(|| failure(ModelBackendFailureCode::SchemaMismatch))?;
        let (shape, values) = output
            .try_extract_tensor::<f32>()
            .map_err(|_| failure(ModelBackendFailureCode::InvalidOutput))?;
        if shape.as_ref() != OUTPUT_SHAPE || values.len() != LANDMARK_PROBABILITY_PIXELS {
            return Err(failure(ModelBackendFailureCode::InvalidOutput));
        }
        let mut copied = [0.0; LANDMARK_PROBABILITY_PIXELS];
        copied.copy_from_slice(values);
        let probabilities = OnnxVisionProbabilities::new(copied)?;
        if cancellation.cancelled.load(Ordering::Acquire) {
            return Err(failure(ModelBackendFailureCode::Cancellation));
        }
        Ok(probabilities)
    }

    /// Executes a lineage-bound request with the model worker's observed start time.
    ///
    /// This checks freshness before reads. The reader checks actual transport
    /// freshness; the runtime must additionally check observed completion against
    /// request and input deadlines before publication. No World entity is emitted.
    /// # Errors
    /// Rejects unloaded/unvalidated/unhealthy/cancelled state, model/revision
    /// mismatch, elapsed deadline or invalid original/prepared payload bytes.
    pub fn infer_at(
        &mut self,
        input: &BoundModelStateInput<OnnxVisionPayload, 2>,
        at: Timestamp,
    ) -> Result<OnnxVisionProbabilities, ModelBackendFailure>
    where
        R: OnnxVisionReader,
    {
        let descriptor = self
            .descriptor
            .ok_or_else(|| failure(ModelBackendFailureCode::ArtifactLoad))?;
        let envelope = input.input();
        if !self.validated
            || !self.health.is_eligible_at(at).unwrap_or(false)
            || envelope.model_id() != descriptor.model_id()
            || envelope.model_revision() != descriptor.revision()
            || at.checked_duration_since(envelope.requested_at()).is_err()
            || at.domain() != envelope.deadline().domain()
            || at.as_nanos() >= envelope.deadline().as_nanos()
        {
            return Err(failure(ModelBackendFailureCode::SchemaMismatch));
        }
        if self
            .cancellation
            .as_ref()
            .is_some_and(|c| c.cancelled.load(Ordering::Acquire))
        {
            return Err(failure(ModelBackendFailureCode::Cancellation));
        }
        input
            .payload()
            .read_prepared_into(
                &mut self.reader,
                at,
                &mut self.image_bytes[..],
                &mut self.tensor_bytes[..],
            )
            .map_err(|error| payload_failure(&error))?;
        for (value, bytes) in self
            .input_values
            .iter_mut()
            .zip(self.tensor_bytes.chunks_exact(4))
        {
            *value = f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        }
        self.run()
    }
}

/// Successful historical model reproduction, separate from physical replay or freshness.
/// Only the adapter can construct this after exact output and projection comparisons.
#[derive(Debug)]
pub struct OnnxVisionReplayEvidence {
    publication: kinetra_core::WorldVisualPublication,
    captured_at: Timestamp,
    probabilities: OnnxVisionProbabilities,
}
impl OnnxVisionReplayEvidence {
    /// Borrows the exact publication whose output and projection were reproduced.
    #[must_use]
    pub const fn publication(&self) -> &kinetra_core::WorldVisualPublication {
        &self.publication
    }
    /// Returns original input retention time, not the current native execution time.
    #[must_use]
    pub const fn captured_at(&self) -> Timestamp {
        self.captured_at
    }
    /// Borrows every actual rerun probability for independent raw-output association.
    #[must_use]
    pub const fn probabilities(&self) -> &OnnxVisionProbabilities {
        &self.probabilities
    }
}
/// Failure of independently configured historical input/output/projection reproduction.
#[derive(Debug)]
pub enum OnnxVisionReplayError {
    /// Publication differs from the independently reviewed task/model/calibration profile.
    Profile(kinetra_core::VisionContractError),
    /// Original two-role request cannot be recovered from the publication.
    Recording(crate::OnnxVisionRecordingError),
    /// Loaded descriptor or retained request differs from the complete expected contract.
    RequestMismatch,
    /// Original retention time is incomparable to or after model completion.
    Time(kinetra_core::TimeError),
    /// Native inference rejected model health, deadline, cancellation or input bytes.
    Inference(ModelBackendFailure),
    /// Any retained output probability bit differs from actual native output.
    Output(OnnxVisionOutputError),
    /// Historical output completion cannot be bound to the original request.
    Binding(kinetra_core::BoundModelStateOutputError),
    /// Frozen extraction/calibration rejects the actual native result.
    Decode(crate::OnnxVisionDecodeError),
    /// Complete interpreted evidence differs from the archived projection.
    ProjectionMismatch,
}
impl fmt::Display for OnnxVisionReplayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Profile(e) => write!(f, "visual replay profile: {e}"),
            Self::Recording(e) => write!(f, "visual replay recording: {e}"),
            Self::RequestMismatch => f.write_str("visual replay descriptor or input differs"),
            Self::Time(e) => write!(f, "visual replay historical time: {e}"),
            Self::Inference(e) => write!(f, "visual replay native inference: {e}"),
            Self::Output(e) => write!(f, "visual replay output: {e}"),
            Self::Binding(e) => write!(f, "visual replay output binding: {e}"),
            Self::Decode(e) => write!(f, "visual replay interpretation: {e}"),
            Self::ProjectionMismatch => f.write_str("visual replay projection differs"),
        }
    }
}
impl Error for OnnxVisionReplayError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Profile(e) => Some(e),
            Self::Recording(e) => Some(e),
            Self::Time(e) => Some(e),
            Self::Inference(e) => Some(e),
            Self::Output(e) => Some(e),
            Self::Binding(e) => Some(e),
            Self::Decode(e) => Some(e),
            _ => None,
        }
    }
}
impl OnnxVisionBackend<crate::OnnxVisionRecording> {
    /// Reproduces one historical publication from immutable retained input and output.
    ///
    /// Caller must first independently joint-replay the selected episode, validate
    /// capture/output metadata association and raw output digest, then load/validate
    /// this backend against the independently reviewed descriptor and known answer.
    /// Profile, exact descriptor/request and capture time are checked before native
    /// inference. All 4,096 probability bit patterns and complete interpreted evidence
    /// must match. Artifact integrity, schema, CPU target and health use existing gates.
    ///
    /// Run only offline, outside control. Historical timestamps reconstruct the old
    /// request; they do not measure this rerun's latency, establish current freshness,
    /// authorize publication/actuation, authenticate evidence or grant resource leases.
    /// Exact comparison qualifies this fixed CPU task, not arbitrary backend tolerance.
    /// No archive parsing or protocol/runtime dependency belongs in this adapter.
    /// # Errors
    /// Preserves named profile/request/time/native/output/interpretation causes and
    /// refuses any partial or mismatched reproduction. Caller still owns unloading.
    pub fn replay_recorded(
        &mut self,
        publication: &kinetra_core::WorldVisualPublication,
        profile: &kinetra_core::VisualPublicationProfile,
        expected: &OnnxVisionProbabilities,
    ) -> Result<OnnxVisionReplayEvidence, OnnxVisionReplayError> {
        publication
            .validate_profile(profile)
            .map_err(OnnxVisionReplayError::Profile)?;
        let request = crate::OnnxVisionRecording::request_from_publication(publication, profile)
            .map_err(OnnxVisionReplayError::Recording)?;
        if self.descriptor != Some(profile.model) || self.reader.request() != &request {
            return Err(OnnxVisionReplayError::RequestMismatch);
        }
        let captured_at = self.reader.captured_at();
        publication
            .completed_at()
            .checked_duration_since(captured_at)
            .map_err(OnnxVisionReplayError::Time)?;
        let probabilities = self
            .infer_at(&request, captured_at)
            .map_err(OnnxVisionReplayError::Inference)?;
        expected
            .verify_exact(&probabilities)
            .map_err(OnnxVisionReplayError::Output)?;
        let mut decoder = crate::OnnxVisionLandmarkDecoder::new(
            profile.model.model_id(),
            profile.model.revision(),
            profile.entity,
            profile.producer,
            request.payload().roles(),
            profile.calibration,
        )
        .map_err(OnnxVisionReplayError::Decode)?;
        let interpreted = decoder
            .decode(
                kinetra_core::BoundModelStateOutput::new(
                    request,
                    probabilities.clone(),
                    publication.completed_at(),
                )
                .map_err(OnnxVisionReplayError::Binding)?,
                publication.projection().processed_at(),
            )
            .map_err(OnnxVisionReplayError::Decode)?;
        if *interpreted.output() != publication.projection() {
            return Err(OnnxVisionReplayError::ProjectionMismatch);
        }
        Ok(OnnxVisionReplayEvidence {
            publication: *publication,
            captured_at,
            probabilities,
        })
    }
}

impl<R> ModelInferenceBackend for OnnxVisionBackend<R> {
    fn load(&mut self, descriptor: ModelDescriptor) -> Result<(), ModelBackendFailure> {
        if self.session.is_some() {
            return Err(failure(ModelBackendFailureCode::ArtifactLoad));
        }
        if descriptor.backend_id() != self.config.backend
            || descriptor.requirements().execution_target_id() != self.config.target
        {
            return Err(failure(ModelBackendFailureCode::ExecutionTargetUnavailable));
        }
        if descriptor.maximum_input_bytes() < 49152
            || descriptor.maximum_output_bytes() < 16384
            || descriptor.policy_contract_revision() != 1
        {
            return Err(failure(ModelBackendFailureCode::SchemaMismatch));
        }
        // One bounded immutable read closes the hash/load path substitution window.
        let mut bytes = Vec::new();
        File::open(&self.config.artifact)
            .and_then(|file| {
                file.take(MAX_VISION_ARTIFACT_BYTES + 1)
                    .read_to_end(&mut bytes)
            })
            .map_err(|_| failure(ModelBackendFailureCode::ArtifactLoad))?;
        if bytes.is_empty()
            || u64::try_from(bytes.len()).map_or(true, |n| n > MAX_VISION_ARTIFACT_BYTES)
        {
            return Err(failure(ModelBackendFailureCode::ArtifactLoad));
        }
        let digest: [u8; 32] = Sha256::digest(&bytes).into();
        if digest != *descriptor.artifact_digest().as_bytes() {
            return Err(failure(ModelBackendFailureCode::ArtifactDigestMismatch));
        }
        ort::init_from(self.config.runtime_library.to_string_lossy())
            .with_name("kinetra-onnx")
            .commit()
            .map_err(|_| failure(ModelBackendFailureCode::ArtifactLoad))?;
        let options = RunOptions::new()
            .map(Arc::new)
            .map_err(|_| failure(ModelBackendFailureCode::ArtifactLoad))?;
        let session = Session::builder()
            .and_then(|b| b.with_optimization_level(GraphOptimizationLevel::Level1))
            .and_then(|b| {
                b.with_intra_threads(usize::from(descriptor.requirements().cpu_threads().get()))
            })
            .and_then(|b| b.with_inter_threads(1))
            .and_then(|b| b.with_execution_providers([CPUExecutionProvider::default().build()]))
            .and_then(|b| b.commit_from_memory(&bytes))
            .map_err(|_| failure(ModelBackendFailureCode::ArtifactLoad))?;
        schema(&session)?;
        self.session = Some(session);
        self.descriptor = Some(descriptor);
        self.validated = false;
        self.cancellation = Some(OnnxVisionCancellationHandle {
            options,
            cancelled: Arc::new(AtomicBool::new(false)),
        });
        Ok(())
    }
    fn validate(
        &mut self,
        descriptor: ModelDescriptor,
        at: Timestamp,
        valid_until: Timestamp,
    ) -> Result<ModelValidationEvidence, ModelBackendFailure> {
        // A failed revalidation must not leave prior readiness usable.
        self.validated = false;
        if self.descriptor != Some(descriptor) {
            return Err(failure(ModelBackendFailureCode::ArtifactDigestMismatch));
        }
        schema(
            self.session
                .as_ref()
                .ok_or_else(|| failure(ModelBackendFailureCode::ArtifactLoad))?,
        )?;
        for channel in 0..3 {
            for pixel in 0..4096 {
                self.input_values[channel * 4096 + pixel] =
                    f32::from(self.config.known.rgb[pixel * 3 + channel]) / 255.0;
            }
        }
        let actual = self.run()?;
        if actual
            .values()
            .iter()
            .zip(self.config.known.probabilities.values())
            .any(|(a, b)| (a - b).abs() > self.config.known.tolerance)
        {
            return Err(failure(ModelBackendFailureCode::KnownAnswerMismatch));
        }
        if at.domain() != valid_until.domain() || at.as_nanos() >= valid_until.as_nanos() {
            return Err(failure(ModelBackendFailureCode::KnownAnswerMismatch));
        }
        let version = self
            .health
            .version()
            .checked_next()
            .map_err(|_| failure(ModelBackendFailureCode::KnownAnswerMismatch))?;
        self.health = ModelHealth::new(
            // The current managed runner owns one generation per backend.
            // Native cancellation epochs are distinct Arc identities, not this
            // runtime-owned health generation.
            1,
            HealthStatus::Healthy,
            self.config.health_source,
            version,
            at,
            valid_until,
        )
        .map_err(|_| failure(ModelBackendFailureCode::KnownAnswerMismatch))?;
        self.validated = true;
        Ok(ModelValidationEvidence::new(
            descriptor.artifact_digest(),
            49152,
            16384,
            1,
            true,
        ))
    }
    fn infer(&mut self, _input: &MotionModelInput) -> Result<MotionAction, ModelBackendFailure> {
        Err(failure(ModelBackendFailureCode::SchemaMismatch))
    }
    fn cancel(&mut self, _id: InferenceId) -> Result<(), ModelBackendFailure> {
        self.cancellation_handle()
            .ok_or_else(|| failure(ModelBackendFailureCode::Cancellation))?
            .cancel()
    }
    fn unload(&mut self) -> Result<(), ModelBackendFailure> {
        self.validated = false;
        self.session = None;
        self.cancellation = None;
        self.descriptor = None;
        Ok(())
    }
    fn health(&self) -> ModelHealth {
        self.health
    }
}

impl<R: OnnxVisionReader> ModelStateInferenceBackend<OnnxVisionPayload, 2>
    for OnnxVisionBackend<R>
{
    type Output = OnnxVisionProbabilities;
    fn infer_state(
        &mut self,
        input: &BoundModelStateInput<OnnxVisionPayload, 2>,
    ) -> Result<Self::Output, ModelBackendFailure> {
        // Runtime state runners validate observed start/completion independently.
        // Standalone worker composition should supply its start clock to infer_at.
        self.infer_at(input, input.input().requested_at())
    }
}

fn schema(session: &Session) -> Result<(), ModelBackendFailure> {
    if session.inputs.len() != 1
        || session.outputs.len() != 1
        || session.inputs[0].name != "landmark_rgb"
        || session.outputs[0].name != "landmark_probabilities"
        || !f32_tensor(&session.inputs[0].input_type, &INPUT_SHAPE)
        || !f32_tensor(&session.outputs[0].output_type, &OUTPUT_SHAPE)
    {
        return Err(failure(ModelBackendFailureCode::SchemaMismatch));
    }
    Ok(())
}
fn f32_tensor(kind: &ValueType, expected: &[i64]) -> bool {
    matches!(kind,ValueType::Tensor{ty:TensorElementType::Float32,shape,..} if shape.as_ref()==expected)
}
fn failure(code: ModelBackendFailureCode) -> ModelBackendFailure {
    ModelBackendFailure::new(code)
}
fn payload_failure(error: &OnnxVisionPayloadError) -> ModelBackendFailure {
    match error {
        OnnxVisionPayloadError::Reader(error) => *error,
        _ => failure(ModelBackendFailureCode::SchemaMismatch),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn output_rejects_invalid_probability_maps() {
        for invalid in [f32::NAN, f32::INFINITY, -0.01, 1.01] {
            let mut values = [0.0; 4096];
            values[23] = invalid;
            assert_eq!(
                OnnxVisionProbabilities::new(values)
                    .expect_err("invalid probability")
                    .code(),
                ModelBackendFailureCode::InvalidOutput
            );
        }
    }
    #[test]
    fn known_answer_and_configuration_reject_unbounded_tolerance_or_missing_identity() {
        for tolerance in [f32::NAN, -0.1, 1.0] {
            assert_eq!(
                OnnxVisionKnownAnswer::new(
                    [0; 12288],
                    OnnxVisionProbabilities::new([0.0; 4096]).expect("valid map"),
                    tolerance
                ),
                Err(OnnxVisionConfigError::KnownAnswerTolerance)
            );
        }
        let known = OnnxVisionKnownAnswer::new(
            [0; 12288],
            OnnxVisionProbabilities::new([0.0; 4096]).expect("valid map"),
            1e-5,
        )
        .expect("known");
        assert_eq!(
            OnnxVisionConfig::new(
                "runtime",
                "model",
                ModelBackendId::from_u128(0),
                ModelExecutionTargetId::from_u128(1),
                StateSourceId::from_u128(2),
                known
            ),
            Err(OnnxVisionConfigError::MissingIdentity)
        );
    }
    #[test]
    fn retained_probability_tensor_is_bit_exact_and_changed_finite_rerun_is_rejected() {
        let mut values = [0.25; 4096];
        values[0] = -0.0;
        values[4095] = 1.0;
        let original = OnnxVisionProbabilities::new(values).expect("valid values");
        let mut bytes = Vec::new();
        original.write_to(&mut bytes).expect("raw output");
        assert_eq!(bytes.len(), 16384);
        let retained = OnnxVisionProbabilities::read_from(&mut bytes.as_slice(), original.digest())
            .expect("exact digest");
        retained
            .verify_exact(&original)
            .expect("all bits unchanged");
        values[0] = 0.0;
        let signed_zero = OnnxVisionProbabilities::new(values).expect("valid signed zero");
        assert!(matches!(
            retained.verify_exact(&signed_zero),
            Err(OnnxVisionOutputError::RerunMismatch)
        ));
        values[234] = 0.5;
        let changed = OnnxVisionProbabilities::new(values).expect("valid changed pixel");
        assert!(matches!(
            retained.verify_exact(&changed),
            Err(OnnxVisionOutputError::RerunMismatch)
        ));
    }
    #[test]
    fn raw_output_reader_rejects_short_oversized_corrupt_and_coherently_invalid_maps() {
        let original = OnnxVisionProbabilities::new([0.25; 4096]).expect("map");
        let mut bytes = Vec::new();
        original.write_to(&mut bytes).expect("save");
        assert!(
            matches!(OnnxVisionProbabilities::read_from(&mut bytes[..16383].as_ref(), original.digest()), Err(OnnxVisionOutputError::Io(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof)
        );
        bytes.push(0);
        assert!(matches!(
            OnnxVisionProbabilities::read_from(&mut bytes.as_slice(), original.digest()),
            Err(OnnxVisionOutputError::TrailingData)
        ));
        bytes.pop();
        bytes[0] ^= 1;
        assert!(matches!(
            OnnxVisionProbabilities::read_from(&mut bytes.as_slice(), original.digest()),
            Err(OnnxVisionOutputError::DigestMismatch)
        ));
        for invalid in [f32::NAN, f32::INFINITY, -0.1, 1.1] {
            bytes[..4].copy_from_slice(&invalid.to_le_bytes());
            let digest = kinetra_core::BulkDataDigest::from_bytes(Sha256::digest(&bytes).into());
            assert!(matches!(
                OnnxVisionProbabilities::read_from(&mut bytes.as_slice(), digest),
                Err(OnnxVisionOutputError::InvalidOutput(_))
            ));
        }
        assert!(matches!(
            OnnxVisionProbabilities::read_from(&mut std::io::repeat(0), original.digest()),
            Err(OnnxVisionOutputError::TrailingData)
        ));
    }
    #[test]
    fn raw_output_retains_write_and_flush_failure_sources() {
        struct Fail(bool);
        impl std::io::Write for Fail {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                if self.0 {
                    Ok(bytes.len())
                } else {
                    Err(std::io::Error::other("write failed"))
                }
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Err(std::io::Error::other("flush failed"))
            }
        }
        let output = OnnxVisionProbabilities::new([0.25; 4096]).expect("map");
        for flush in [false, true] {
            let error = output.write_to(&mut Fail(flush)).expect_err("I/O failure");
            assert!(
                error
                    .source()
                    .expect("preserved I/O source")
                    .to_string()
                    .contains(if flush {
                        "flush failed"
                    } else {
                        "write failed"
                    })
            );
        }
    }
}
