//! CPU-only ONNX Runtime adapters for typed motion, state and image contracts.
//!
//! Native ONNX values, sessions, and cancellation controls never cross this
//! crate's public boundary. Loading and inference belong on a platform-owned
//! model worker and must never run on an actuator-owning control path.

mod backend;
mod config;
mod state_backend;
mod state_payload;
mod vision;
mod vision_payload;
mod vision_postprocess;

pub use backend::{OnnxCancellationHandle, OnnxMotionBackend};
pub use config::{OnnxMotionConfig, OnnxMotionConfigError};
pub use state_backend::{
    OnnxFixedStateBackend, OnnxLandmarkDecodeError, OnnxPlanarLandmarkDecoder,
    OnnxStateTensorOutput,
};
pub use state_payload::{
    MAX_ONNX_TENSOR_BYTES, OnnxStateTensorPayload, OnnxStateTensorPayloadError,
    OnnxStateTensorReadError, OnnxTensorElementType, OnnxTensorReader,
};
pub use vision::{
    LANDMARK_PROBABILITY_PIXELS, MAX_VISION_ARTIFACT_BYTES, OnnxVisionBackend,
    OnnxVisionCancellationHandle, OnnxVisionConfig, OnnxVisionConfigError, OnnxVisionKnownAnswer,
    OnnxVisionOutputError, OnnxVisionProbabilities, OnnxVisionReplayError,
    OnnxVisionReplayEvidence,
};
pub use vision_payload::{
    OnnxVisionCaptureError, OnnxVisionCaptureSpec, OnnxVisionCapturedFrame, OnnxVisionPayload,
    OnnxVisionPayloadError, OnnxVisionReader, OnnxVisionRecording, OnnxVisionRecordingError,
    VisionInputRoles,
};
pub use vision_postprocess::{
    LANDMARK_FOREGROUND_THRESHOLD, LANDMARK_MAXIMUM_AREA, LANDMARK_MINIMUM_AREA,
    LANDMARK_MINIMUM_MEAN, OnnxLandmarkExtractor, OnnxVisionDecodeError, OnnxVisionLandmark,
    OnnxVisionLandmarkDecoder,
};
