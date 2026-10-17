use std::{error::Error, fmt, path::PathBuf};

use kinetra_core::{FrameId, ModelBackendId, ModelExecutionTargetId, StateSourceId};

/// Validated fixed-shape configuration for one CPU motion-policy model.
#[derive(Debug, Clone, PartialEq)]
pub struct OnnxMotionConfig {
    artifact_path: PathBuf,
    backend_id: ModelBackendId,
    body_frame: FrameId,
    execution_target_id: ModelExecutionTargetId,
    health_source: StateSourceId,
    input_name: String,
    known_input: [f32; 6],
    known_output: [f32; 3],
    known_output_tolerance: f32,
    output_name: String,
    runtime_library_path: PathBuf,
}

impl OnnxMotionConfig {
    /// Creates the private adapter schema and known-answer contract.
    ///
    /// # Errors
    ///
    /// Rejects empty paths or tensor names, non-finite vectors, and a negative
    /// or non-finite known-answer tolerance.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        runtime_library_path: impl Into<PathBuf>,
        artifact_path: impl Into<PathBuf>,
        backend_id: ModelBackendId,
        execution_target_id: ModelExecutionTargetId,
        body_frame: FrameId,
        health_source: StateSourceId,
        input_name: impl Into<String>,
        output_name: impl Into<String>,
        known_input: [f32; 6],
        known_output: [f32; 3],
        known_output_tolerance: f32,
    ) -> Result<Self, OnnxMotionConfigError> {
        let runtime_library_path = runtime_library_path.into();
        let artifact_path = artifact_path.into();
        let input_name = input_name.into();
        let output_name = output_name.into();
        if runtime_library_path.as_os_str().is_empty() {
            return Err(OnnxMotionConfigError::EmptyRuntimeLibraryPath);
        }
        if artifact_path.as_os_str().is_empty() {
            return Err(OnnxMotionConfigError::EmptyArtifactPath);
        }
        if input_name.is_empty() {
            return Err(OnnxMotionConfigError::EmptyInputName);
        }
        if output_name.is_empty() {
            return Err(OnnxMotionConfigError::EmptyOutputName);
        }
        if known_input
            .iter()
            .chain(known_output.iter())
            .any(|value| !value.is_finite())
        {
            return Err(OnnxMotionConfigError::NonFiniteKnownAnswer);
        }
        if !known_output_tolerance.is_finite() || known_output_tolerance < 0.0 {
            return Err(OnnxMotionConfigError::InvalidKnownAnswerTolerance);
        }
        Ok(Self {
            artifact_path,
            backend_id,
            body_frame,
            execution_target_id,
            health_source,
            input_name,
            known_input,
            known_output,
            known_output_tolerance,
            output_name,
            runtime_library_path,
        })
    }

    pub(crate) fn artifact_path(&self) -> &std::path::Path {
        &self.artifact_path
    }
    pub(crate) const fn backend_id(&self) -> ModelBackendId {
        self.backend_id
    }
    pub(crate) const fn body_frame(&self) -> FrameId {
        self.body_frame
    }
    pub(crate) const fn execution_target_id(&self) -> ModelExecutionTargetId {
        self.execution_target_id
    }
    pub(crate) const fn health_source(&self) -> StateSourceId {
        self.health_source
    }
    pub(crate) fn input_name(&self) -> &str {
        &self.input_name
    }
    pub(crate) const fn known_input(&self) -> [f32; 6] {
        self.known_input
    }
    pub(crate) const fn known_output(&self) -> [f32; 3] {
        self.known_output
    }
    pub(crate) const fn known_output_tolerance(&self) -> f32 {
        self.known_output_tolerance
    }
    pub(crate) fn output_name(&self) -> &str {
        &self.output_name
    }
    pub(crate) fn runtime_library_path(&self) -> &std::path::Path {
        &self.runtime_library_path
    }
}

/// Invalid CPU ONNX adapter configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnnxMotionConfigError {
    /// Native runtime library path was empty.
    EmptyRuntimeLibraryPath,
    /// Model artifact path was empty.
    EmptyArtifactPath,
    /// Input tensor name was empty.
    EmptyInputName,
    /// Output tensor name was empty.
    EmptyOutputName,
    /// A known-answer input or output value was NaN or infinite.
    NonFiniteKnownAnswer,
    /// Known-answer tolerance was negative, NaN, or infinite.
    InvalidKnownAnswerTolerance,
}

impl fmt::Display for OnnxMotionConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyRuntimeLibraryPath => {
                formatter.write_str("ONNX Runtime library path must not be empty")
            }
            Self::EmptyArtifactPath => {
                formatter.write_str("ONNX model artifact path must not be empty")
            }
            Self::EmptyInputName => formatter.write_str("ONNX input name must not be empty"),
            Self::EmptyOutputName => formatter.write_str("ONNX output name must not be empty"),
            Self::NonFiniteKnownAnswer => {
                formatter.write_str("ONNX known-answer values must be finite")
            }
            Self::InvalidKnownAnswerTolerance => {
                formatter.write_str("ONNX known-answer tolerance must be finite and non-negative")
            }
        }
    }
}

impl Error for OnnxMotionConfigError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_config_rejects_non_finite_known_answer() {
        let result = OnnxMotionConfig::new(
            "runtime.dylib",
            "policy.onnx",
            ModelBackendId::from_u128(1),
            ModelExecutionTargetId::from_u128(2),
            FrameId::from_u128(3),
            StateSourceId::from_u128(4),
            "motion_input",
            "motion_output",
            [f32::NAN, 0.0, 0.0, 0.0, 0.0, 0.0],
            [0.0; 3],
            1.0e-6,
        );

        assert_eq!(result, Err(OnnxMotionConfigError::NonFiniteKnownAnswer));
    }
}
