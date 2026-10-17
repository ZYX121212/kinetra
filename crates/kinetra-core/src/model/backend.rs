use std::{error::Error, fmt};

use crate::{
    BoundModelStateInput, ModelArtifactDigest, ModelDescriptor, ModelHealth, ModelStatePayload,
    MotionAction, MotionModelInput,
};

/// Stable category of an adapter-owned model backend failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModelBackendFailureCode {
    /// The immutable artifact could not be loaded.
    ArtifactLoad,
    /// Artifact content did not match its declared digest.
    ArtifactDigestMismatch,
    /// Input or output schema did not match the private adapter contract.
    SchemaMismatch,
    /// The known-answer validation vector failed.
    KnownAnswerMismatch,
    /// The configured execution target was unavailable.
    ExecutionTargetUnavailable,
    /// Backend inference failed after accepting the request.
    Inference,
    /// Backend output was malformed, non-finite, or outside the typed contract.
    InvalidOutput,
    /// Backend cancellation or cleanup failed.
    Cancellation,
}

/// Named backend failure without leaking backend-specific objects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelBackendFailure {
    code: ModelBackendFailureCode,
}

impl ModelBackendFailure {
    /// Creates a stable adapter failure category.
    #[must_use]
    pub const fn new(code: ModelBackendFailureCode) -> Self {
        Self { code }
    }
    /// Returns the stable failure category.
    #[must_use]
    pub const fn code(self) -> ModelBackendFailureCode {
        self.code
    }
}

impl fmt::Display for ModelBackendFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "model backend failure: {:?}", self.code)
    }
}

impl Error for ModelBackendFailure {}

/// Evidence produced by schema and known-answer validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelValidationEvidence {
    artifact_digest: ModelArtifactDigest,
    fixed_input_bytes: u64,
    fixed_output_bytes: u64,
    known_answer_passed: bool,
    policy_contract_revision: u32,
}

impl ModelValidationEvidence {
    /// Creates exact validation evidence returned by an adapter.
    #[must_use]
    pub const fn new(
        artifact_digest: ModelArtifactDigest,
        fixed_input_bytes: u64,
        fixed_output_bytes: u64,
        policy_contract_revision: u32,
        known_answer_passed: bool,
    ) -> Self {
        Self {
            artifact_digest,
            fixed_input_bytes,
            fixed_output_bytes,
            known_answer_passed,
            policy_contract_revision,
        }
    }
    /// Returns the validated digest.
    #[must_use]
    pub const fn artifact_digest(self) -> ModelArtifactDigest {
        self.artifact_digest
    }
    /// Returns the exact input buffer size.
    #[must_use]
    pub const fn fixed_input_bytes(self) -> u64 {
        self.fixed_input_bytes
    }
    /// Returns the exact output buffer size.
    #[must_use]
    pub const fn fixed_output_bytes(self) -> u64 {
        self.fixed_output_bytes
    }
    /// Returns the validated policy-contract revision.
    #[must_use]
    pub const fn policy_contract_revision(self) -> u32 {
        self.policy_contract_revision
    }
    /// Returns known-answer validation status.
    #[must_use]
    pub const fn known_answer_passed(self) -> bool {
        self.known_answer_passed
    }
    /// Checks evidence against immutable descriptor bounds and identity.
    #[must_use]
    pub fn matches_descriptor(self, descriptor: ModelDescriptor) -> bool {
        self.artifact_digest == descriptor.artifact_digest()
            && self.fixed_input_bytes <= descriptor.maximum_input_bytes()
            && self.fixed_output_bytes <= descriptor.maximum_output_bytes()
            && self.policy_contract_revision == descriptor.policy_contract_revision()
            && self.known_answer_passed
    }
}

/// Backend boundary for one typed motion-policy model.
///
/// Implementations own no device or execution authority. Runtime code calls
/// this trait only from a platform-owned inference worker outside control.
pub trait ModelInferenceBackend {
    /// Loads immutable backend resources for `descriptor`.
    ///
    /// # Errors
    ///
    /// Returns a named adapter failure without leaking native values.
    fn load(&mut self, descriptor: ModelDescriptor) -> Result<(), ModelBackendFailure>;

    /// Validates digest, private schema, fixed bounds, and known-answer data.
    ///
    /// # Errors
    ///
    /// Returns a named adapter failure when readiness cannot be proven.
    fn validate(
        &mut self,
        descriptor: ModelDescriptor,
        validated_at: crate::Timestamp,
        health_valid_until: crate::Timestamp,
    ) -> Result<ModelValidationEvidence, ModelBackendFailure>;

    /// Executes one already validated typed request.
    ///
    /// # Errors
    ///
    /// Returns a named adapter failure when no typed output can be produced.
    fn infer(&mut self, input: &MotionModelInput) -> Result<MotionAction, ModelBackendFailure>;

    /// Requests best-effort cleanup for one inference identity.
    ///
    /// # Errors
    ///
    /// Returns a named adapter failure when cancellation cleanup fails.
    fn cancel(&mut self, inference_id: crate::InferenceId) -> Result<(), ModelBackendFailure>;

    /// Releases the loaded backend artifact and native execution resources.
    ///
    /// This method runs on a deployment or inference worker, never on an
    /// actuator control path. It must be safe to call after a failed load or
    /// validation attempt so candidate cleanup cannot depend on readiness.
    ///
    /// # Errors
    ///
    /// Returns a named cleanup failure when resource release cannot be
    /// completed.
    fn unload(&mut self) -> Result<(), ModelBackendFailure>;

    /// Returns the latest adapter-owned health evidence.
    fn health(&self) -> ModelHealth;
}

/// Backend boundary for a heterogeneous model request.
///
/// The payload type is selected by the adapter, so the core never needs an
/// erased value container. Implementations run on an inference worker and own
/// no device, actuator, or execution authority.
pub trait ModelStateInferenceBackend<P, const FIELDS: usize>
where
    P: ModelStatePayload<FIELDS>,
{
    /// Adapter-specific typed output.
    type Output;

    /// Executes one lineage-bound heterogeneous request.
    ///
    /// # Errors
    ///
    /// Returns a named adapter failure when no typed output can be produced.
    fn infer_state(
        &mut self,
        input: &BoundModelStateInput<P, FIELDS>,
    ) -> Result<Self::Output, ModelBackendFailure>;
}
