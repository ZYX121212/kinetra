use std::{fs::File, io::Read, sync::Arc};

use kinetra_core::{
    HealthStatus, InferenceId, ModelArtifactDigest, ModelBackendFailure, ModelBackendFailureCode,
    ModelDescriptor, ModelHealth, ModelInferenceBackend, ModelValidationEvidence, MotionAction,
    MotionIntent, MotionModelInput, PlanarVelocity, StateVersion, Timestamp,
};
use ort::{
    execution_providers::CPUExecutionProvider,
    session::{Session, builder::GraphOptimizationLevel, run_options::RunOptions},
    tensor::TensorElementType,
    value::{TensorRef, ValueType},
};
use sha2::{Digest, Sha256};

use crate::OnnxMotionConfig;

const INPUT_SHAPE: [i64; 2] = [1, 6];
const OUTPUT_SHAPE: [i64; 2] = [1, 3];
const INPUT_BYTES: u64 = 6 * size_of::<f32>() as u64;
const OUTPUT_BYTES: u64 = 3 * size_of::<f32>() as u64;

/// Thread-safe best-effort termination control for the current ONNX run.
///
/// A platform may clone this handle before moving the backend onto its model
/// worker. Termination is cleanup only; Kinetra timestamps still decide whether
/// an output met its deadline.
#[derive(Clone)]
pub struct OnnxCancellationHandle {
    run_options: Arc<RunOptions>,
}

impl std::fmt::Debug for OnnxCancellationHandle {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("OnnxCancellationHandle")
            .finish_non_exhaustive()
    }
}

impl OnnxCancellationHandle {
    /// Requests ONNX Runtime to terminate the associated run.
    ///
    /// # Errors
    ///
    /// Returns a named cancellation failure if the native runtime rejects the
    /// request.
    pub fn cancel(&self) -> Result<(), ModelBackendFailure> {
        self.run_options
            .terminate()
            .map_err(|_error| ModelBackendFailure::new(ModelBackendFailureCode::Cancellation))
    }
}

/// One CPU-only, fixed-shape ONNX motion-policy session.
pub struct OnnxMotionBackend {
    config: OnnxMotionConfig,
    descriptor: Option<ModelDescriptor>,
    health: ModelHealth,
    run_options: Option<Arc<RunOptions>>,
    session: Option<Session>,
}

impl std::fmt::Debug for OnnxMotionBackend {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("OnnxMotionBackend")
            .field("config", &self.config)
            .field("descriptor", &self.descriptor)
            .field("health", &self.health)
            .field("loaded", &self.session.is_some())
            .finish_non_exhaustive()
    }
}

impl OnnxMotionBackend {
    /// Creates an unloaded adapter with explicit initial health evidence.
    ///
    /// Construction does not load a native library or model artifact.
    ///
    /// # Errors
    ///
    /// Returns a named adapter failure for invalid health or native run options.
    pub fn new(
        config: OnnxMotionConfig,
        created_at: Timestamp,
        initial_health_valid_until: Timestamp,
    ) -> Result<Self, ModelBackendFailure> {
        let health = ModelHealth::new(
            1,
            HealthStatus::Unknown,
            config.health_source(),
            StateVersion::new(0),
            created_at,
            initial_health_valid_until,
        )
        .map_err(|_error| ModelBackendFailure::new(ModelBackendFailureCode::ArtifactLoad))?;
        Ok(Self {
            config,
            descriptor: None,
            health,
            run_options: None,
            session: None,
        })
    }

    /// Returns a handle that can request cleanup from another worker thread.
    #[must_use]
    pub fn cancellation_handle(&self) -> Option<OnnxCancellationHandle> {
        self.run_options
            .as_ref()
            .map(|run_options| OnnxCancellationHandle {
                run_options: Arc::clone(run_options),
            })
    }

    fn verify_artifact_digest(
        &self,
        expected: ModelArtifactDigest,
    ) -> Result<(), ModelBackendFailure> {
        let mut file = File::open(self.config.artifact_path())
            .map_err(|_error| ModelBackendFailure::new(ModelBackendFailureCode::ArtifactLoad))?;
        let mut hasher = Sha256::new();
        let mut buffer = [0_u8; 8192];
        loop {
            let read = file.read(&mut buffer).map_err(|_error| {
                ModelBackendFailure::new(ModelBackendFailureCode::ArtifactLoad)
            })?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
        }
        let actual: [u8; 32] = hasher.finalize().into();
        if actual == *expected.as_bytes() {
            Ok(())
        } else {
            Err(ModelBackendFailure::new(
                ModelBackendFailureCode::ArtifactDigestMismatch,
            ))
        }
    }

    fn validate_schema(&self) -> Result<(), ModelBackendFailure> {
        let session = self
            .session
            .as_ref()
            .ok_or_else(|| ModelBackendFailure::new(ModelBackendFailureCode::ArtifactLoad))?;
        if session.inputs.len() != 1
            || session.outputs.len() != 1
            || session.inputs[0].name != self.config.input_name()
            || session.outputs[0].name != self.config.output_name()
            || !is_f32_tensor(&session.inputs[0].input_type, &INPUT_SHAPE)
            || !is_f32_tensor(&session.outputs[0].output_type, &OUTPUT_SHAPE)
        {
            return Err(ModelBackendFailure::new(
                ModelBackendFailureCode::SchemaMismatch,
            ));
        }
        Ok(())
    }

    pub(crate) fn run_values(&mut self, input: [f32; 6]) -> Result<[f32; 3], ModelBackendFailure> {
        let run_options = self
            .run_options
            .as_ref()
            .ok_or_else(|| ModelBackendFailure::new(ModelBackendFailureCode::ArtifactLoad))?;
        run_options
            .unterminate()
            .map_err(|_error| ModelBackendFailure::new(ModelBackendFailureCode::Inference))?;
        let tensor = TensorRef::from_array_view(([1_usize, 6], &input[..]))
            .map_err(|_error| ModelBackendFailure::new(ModelBackendFailureCode::Inference))?;
        let session = self
            .session
            .as_mut()
            .ok_or_else(|| ModelBackendFailure::new(ModelBackendFailureCode::ArtifactLoad))?;
        let outputs = session
            .run_with_options(ort::inputs![tensor], run_options.as_ref())
            .map_err(|_error| ModelBackendFailure::new(ModelBackendFailureCode::Inference))?;
        let value = outputs
            .get(self.config.output_name())
            .ok_or_else(|| ModelBackendFailure::new(ModelBackendFailureCode::SchemaMismatch))?;
        let (shape, values) = value
            .try_extract_tensor::<f32>()
            .map_err(|_error| ModelBackendFailure::new(ModelBackendFailureCode::InvalidOutput))?;
        if shape.as_ref() != OUTPUT_SHAPE
            || values.len() != 3
            || values.iter().any(|value| !value.is_finite())
        {
            return Err(ModelBackendFailure::new(
                ModelBackendFailureCode::InvalidOutput,
            ));
        }
        Ok([values[0], values[1], values[2]])
    }

    fn encode(input: &MotionModelInput) -> Result<[f32; 6], ModelBackendFailure> {
        let current = input.current_pose();
        let target = match input.intent() {
            MotionIntent::Stop => current,
            MotionIntent::MoveTo { target } => target,
        };
        Ok([
            checked_f32(current.x_meters())?,
            checked_f32(current.y_meters())?,
            checked_f32(current.heading_radians())?,
            checked_f32(target.x_meters())?,
            checked_f32(target.y_meters())?,
            checked_f32(target.heading_radians())?,
        ])
    }
}

impl ModelInferenceBackend for OnnxMotionBackend {
    fn load(&mut self, descriptor: ModelDescriptor) -> Result<(), ModelBackendFailure> {
        if descriptor.backend_id() != self.config.backend_id()
            || descriptor.requirements().execution_target_id() != self.config.execution_target_id()
        {
            return Err(ModelBackendFailure::new(
                ModelBackendFailureCode::ExecutionTargetUnavailable,
            ));
        }
        self.verify_artifact_digest(descriptor.artifact_digest())?;
        ort::init_from(self.config.runtime_library_path().to_string_lossy())
            .with_name("kinetra-onnx")
            .commit()
            .map_err(|_error| ModelBackendFailure::new(ModelBackendFailureCode::ArtifactLoad))?;
        let run_options = RunOptions::new()
            .map(Arc::new)
            .map_err(|_error| ModelBackendFailure::new(ModelBackendFailureCode::ArtifactLoad))?;
        let threads = usize::from(descriptor.requirements().cpu_threads().get());
        let builder = Session::builder()
            .and_then(|builder| builder.with_optimization_level(GraphOptimizationLevel::Level1))
            .and_then(|builder| builder.with_intra_threads(threads))
            .and_then(|builder| builder.with_inter_threads(1))
            .and_then(|builder| {
                builder.with_execution_providers([CPUExecutionProvider::default().build()])
            })
            .map_err(|_error| ModelBackendFailure::new(ModelBackendFailureCode::ArtifactLoad))?;
        let session = builder
            .commit_from_file(self.config.artifact_path())
            .map_err(|_error| ModelBackendFailure::new(ModelBackendFailureCode::ArtifactLoad))?;
        self.descriptor = Some(descriptor);
        self.run_options = Some(run_options);
        self.session = Some(session);
        Ok(())
    }

    fn validate(
        &mut self,
        descriptor: ModelDescriptor,
        validated_at: Timestamp,
        health_valid_until: Timestamp,
    ) -> Result<ModelValidationEvidence, ModelBackendFailure> {
        if self.descriptor != Some(descriptor) {
            return Err(ModelBackendFailure::new(
                ModelBackendFailureCode::ArtifactDigestMismatch,
            ));
        }
        self.validate_schema()?;
        let actual = self.run_values(self.config.known_input())?;
        let expected = self.config.known_output();
        if actual.iter().zip(expected).any(|(actual, expected)| {
            (actual - expected).abs() > self.config.known_output_tolerance()
        }) {
            return Err(ModelBackendFailure::new(
                ModelBackendFailureCode::KnownAnswerMismatch,
            ));
        }
        self.health = ModelHealth::new(
            1,
            HealthStatus::Healthy,
            self.config.health_source(),
            StateVersion::new(1),
            validated_at,
            health_valid_until,
        )
        .map_err(|_error| ModelBackendFailure::new(ModelBackendFailureCode::KnownAnswerMismatch))?;
        Ok(ModelValidationEvidence::new(
            descriptor.artifact_digest(),
            INPUT_BYTES,
            OUTPUT_BYTES,
            descriptor.policy_contract_revision(),
            true,
        ))
    }

    fn infer(&mut self, input: &MotionModelInput) -> Result<MotionAction, ModelBackendFailure> {
        let values = self.run_values(Self::encode(input)?)?;
        let velocity = PlanarVelocity::new(
            self.config.body_frame(),
            f64::from(values[0]),
            f64::from(values[1]),
            f64::from(values[2]),
        )
        .map_err(|_error| ModelBackendFailure::new(ModelBackendFailureCode::InvalidOutput))?;
        if velocity.is_stationary() {
            Ok(MotionAction::Stop)
        } else {
            Ok(MotionAction::ApplyVelocity { velocity })
        }
    }

    fn cancel(&mut self, _inference_id: InferenceId) -> Result<(), ModelBackendFailure> {
        self.cancellation_handle()
            .ok_or_else(|| ModelBackendFailure::new(ModelBackendFailureCode::Cancellation))?
            .cancel()
    }

    fn unload(&mut self) -> Result<(), ModelBackendFailure> {
        self.session = None;
        self.run_options = None;
        self.descriptor = None;
        Ok(())
    }

    fn health(&self) -> ModelHealth {
        self.health
    }
}

#[allow(clippy::cast_possible_truncation)]
fn checked_f32(value: f64) -> Result<f32, ModelBackendFailure> {
    if !value.is_finite() || value > f64::from(f32::MAX) || value < f64::from(f32::MIN) {
        return Err(ModelBackendFailure::new(
            ModelBackendFailureCode::InvalidOutput,
        ));
    }
    Ok(value as f32)
}

fn is_f32_tensor(value_type: &ValueType, expected_shape: &[i64]) -> bool {
    matches!(
        value_type,
        ValueType::Tensor {
            ty: TensorElementType::Float32,
            shape,
            ..
        } if shape.as_ref() == expected_shape
    )
}
