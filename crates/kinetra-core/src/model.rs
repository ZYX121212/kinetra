//! Backend-independent contracts for managed motion models.

mod backend;
mod descriptor;
mod history;
mod inference;
mod lifecycle;
mod recording;

pub use recording::{
    ModelDeploymentReceiptSink, ModelDeploymentRecordingError, ModelDeploymentRecordingStatus,
};

pub use backend::{
    ModelBackendFailure, ModelBackendFailureCode, ModelInferenceBackend,
    ModelStateInferenceBackend, ModelValidationEvidence,
};
pub use descriptor::{
    ModelArtifactDigest, ModelDescriptor, ModelDescriptorError, ModelExecutionResourceRequirement,
    ModelFallback, ModelLatencyContract, ModelResourceEligibilityError, ModelResourceLeaseSet,
    ModelResourceRequirement, ModelResourceRole, ModelRevision, ModelRevisionError,
    ModelRuntimeRequirements,
};
pub use history::{ModelDeploymentHistory, ModelDeploymentHistoryError, ModelDeploymentUseError};
pub use inference::{
    BoundModelStateInput, BoundModelStateOutput, BoundModelStateOutputError,
    ModelFallbackSelection, ModelInferenceOutcome, ModelInferenceRejectionReason,
    ModelLineageField, ModelPolicySelection, ModelStateInput, ModelStateInputError,
    ModelStatePayload, MotionModelInput, MotionModelInputError, MotionModelOutput,
    MotionModelOutputError, MotionModelReceipt,
};
pub use lifecycle::{
    ModelDeploymentAction, ModelDeploymentFailureReason, ModelDeploymentLeaseEvidence,
    ModelDeploymentOutcome, ModelDeploymentReceipt, ModelDeploymentReceiptError,
    ModelDeploymentSnapshot, ModelEligibilityError, ModelEligibilityEvidence, ModelHealth,
    ModelHealthError, ModelLifecycleError, ModelLifecycleState, ModelLifecycleTransition,
};

#[cfg(test)]
mod tests;
