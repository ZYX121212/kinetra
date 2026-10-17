use std::{error::Error, fmt, num::NonZeroU16, time::Duration};

use crate::{
    ExecutionId, ModelBackendId, ModelExecutionTargetId, ModelId, PolicyId, ResourceCapacity,
    ResourceGeneration, ResourceId, ResourceLease, ResourceLeaseError, TimeError, Timestamp,
};

/// Non-zero immutable release revision of a model artifact.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ModelRevision(u64);

impl ModelRevision {
    /// Creates a non-zero model revision.
    ///
    /// # Errors
    ///
    /// Returns [`ModelRevisionError::Zero`] when `value` is zero.
    pub const fn new(value: u64) -> Result<Self, ModelRevisionError> {
        if value == 0 {
            Err(ModelRevisionError::Zero)
        } else {
            Ok(Self(value))
        }
    }

    /// Returns the stable numeric revision.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Failure to construct a model revision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelRevisionError {
    /// Revision zero is reserved for an absent revision.
    Zero,
}

impl fmt::Display for ModelRevisionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("model revision must be non-zero")
    }
}

impl Error for ModelRevisionError {}

/// Fixed SHA-256 digest of an immutable model artifact.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ModelArtifactDigest([u8; 32]);

impl ModelArtifactDigest {
    /// Creates a digest from its exact 32-byte representation.
    #[must_use]
    pub const fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// Borrows the exact digest bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

/// Exclusive inference-duration contract for one deployment class.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ModelLatencyContract {
    maximum_inference_duration: Duration,
}

impl ModelLatencyContract {
    /// Creates a non-zero maximum inference duration.
    ///
    /// # Errors
    ///
    /// Returns [`ModelDescriptorError::ZeroMaximumInferenceDuration`] for a
    /// zero duration.
    pub fn new(maximum_inference_duration: Duration) -> Result<Self, ModelDescriptorError> {
        if maximum_inference_duration.is_zero() {
            return Err(ModelDescriptorError::ZeroMaximumInferenceDuration);
        }
        Ok(Self {
            maximum_inference_duration,
        })
    }

    /// Returns the declared maximum inference duration.
    #[must_use]
    pub const fn maximum_inference_duration(self) -> Duration {
        self.maximum_inference_duration
    }
}

/// One finite resource registration required by a model runtime role.
///
/// The requirement names an arbiter-owned resource registration. It does not
/// grant access to an accelerator, allocator, device, or backend session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ModelResourceRequirement {
    resource_id: ResourceId,
    generation: ResourceGeneration,
    units: ResourceCapacity,
}

impl ModelResourceRequirement {
    /// Creates an exact model-resource requirement.
    #[must_use]
    pub const fn new(
        resource_id: ResourceId,
        generation: ResourceGeneration,
        units: ResourceCapacity,
    ) -> Self {
        Self {
            resource_id,
            generation,
            units,
        }
    }

    /// Returns the required resource identity.
    #[must_use]
    pub const fn resource_id(self) -> ResourceId {
        self.resource_id
    }

    /// Returns the required registration generation.
    #[must_use]
    pub const fn generation(self) -> ResourceGeneration {
        self.generation
    }

    /// Returns the minimum number of reserved execution units.
    #[must_use]
    pub const fn units(self) -> ResourceCapacity {
        self.units
    }
}

/// Backward-compatible name for a model execution-slot requirement.
pub type ModelExecutionResourceRequirement = ModelResourceRequirement;

/// Semantic role of a finite resource required by a model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModelResourceRole {
    /// Logical CPU threads reserved for the backend.
    CpuThreads,
    /// RAM or VRAM bytes reserved for the backend.
    MemoryBytes,
    /// One or more CPU, GPU, NPU, or accelerator execution slots.
    ExecutionSlot,
    /// Exclusive coordinator slot for a model lifecycle mutation.
    DeploymentSlot,
}

/// Exact finite resource leases supplied for one model inference.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct ModelResourceLeaseSet {
    cpu: Option<ResourceLease>,
    memory: Option<ResourceLease>,
    execution: Option<ResourceLease>,
}

impl ModelResourceLeaseSet {
    /// Creates an exact role-indexed lease set.
    #[must_use]
    pub const fn new(
        cpu: Option<ResourceLease>,
        memory: Option<ResourceLease>,
        execution: Option<ResourceLease>,
    ) -> Self {
        Self {
            cpu,
            memory,
            execution,
        }
    }

    /// Creates a set containing only one execution-slot lease.
    #[must_use]
    pub const fn execution_only(execution: ResourceLease) -> Self {
        Self::new(None, None, Some(execution))
    }

    /// Returns the CPU-thread lease.
    #[must_use]
    pub const fn cpu(&self) -> Option<ResourceLease> {
        self.cpu
    }

    /// Returns the memory-byte lease.
    #[must_use]
    pub const fn memory(&self) -> Option<ResourceLease> {
        self.memory
    }

    /// Returns the execution-slot lease.
    #[must_use]
    pub const fn execution(&self) -> Option<ResourceLease> {
        self.execution
    }

    /// Returns whether no finite model resource evidence is present.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.cpu.is_none() && self.memory.is_none() && self.execution.is_none()
    }
}

/// Bounded model runtime requirements used by admission and backend adapters.
///
/// CPU threads and memory bytes are declared adapter ceilings. An optional
/// execution resource makes finite compute or accelerator admission
/// independently verifiable before inference begins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ModelRuntimeRequirements {
    cpu_threads: NonZeroU16,
    cpu_resource: Option<ModelResourceRequirement>,
    maximum_memory_bytes: u64,
    memory_resource: Option<ModelResourceRequirement>,
    execution_target_id: ModelExecutionTargetId,
    execution_resource: Option<ModelResourceRequirement>,
}

impl ModelRuntimeRequirements {
    /// Creates fixed CPU-thread, memory, and execution-target requirements.
    ///
    /// # Errors
    ///
    /// Returns [`ModelDescriptorError::ZeroMaximumMemoryBytes`] when the
    /// declared memory ceiling is zero.
    pub const fn new(
        cpu_threads: NonZeroU16,
        maximum_memory_bytes: u64,
        execution_target_id: ModelExecutionTargetId,
    ) -> Result<Self, ModelDescriptorError> {
        if maximum_memory_bytes == 0 {
            return Err(ModelDescriptorError::ZeroMaximumMemoryBytes);
        }
        Ok(Self {
            cpu_threads,
            cpu_resource: None,
            maximum_memory_bytes,
            memory_resource: None,
            execution_target_id,
            execution_resource: None,
        })
    }

    /// Requires CPU-thread resource units for every inference.
    ///
    /// # Errors
    ///
    /// Returns a typed error when the role is already configured, its identity
    /// is used by another role, or the reservation is smaller than
    /// `cpu_threads`.
    pub const fn with_cpu_resource(
        mut self,
        requirement: ModelResourceRequirement,
    ) -> Result<Self, ModelDescriptorError> {
        if self.cpu_resource.is_some() {
            return Err(ModelDescriptorError::DuplicateModelResourceRole(
                ModelResourceRole::CpuThreads,
            ));
        }
        if let Some(existing) = self.memory_resource {
            if existing.resource_id().as_u128() == requirement.resource_id().as_u128() {
                return Err(ModelDescriptorError::DuplicateModelResource {
                    resource_id: requirement.resource_id(),
                    existing_role: ModelResourceRole::MemoryBytes,
                    new_role: ModelResourceRole::CpuThreads,
                });
            }
        }
        if let Some(existing) = self.execution_resource {
            if existing.resource_id().as_u128() == requirement.resource_id().as_u128() {
                return Err(ModelDescriptorError::DuplicateModelResource {
                    resource_id: requirement.resource_id(),
                    existing_role: ModelResourceRole::ExecutionSlot,
                    new_role: ModelResourceRole::CpuThreads,
                });
            }
        }
        let required = self.cpu_threads.get() as u64;
        if requirement.units().get() < required {
            return Err(ModelDescriptorError::InsufficientCpuResourceUnits {
                required,
                declared: requirement.units().get(),
            });
        }
        self.cpu_resource = Some(requirement);
        Ok(self)
    }

    /// Requires RAM or VRAM byte units for every inference.
    ///
    /// # Errors
    ///
    /// Returns a typed error when the role is already configured, its identity
    /// is used by another role, or the reservation is below
    /// `maximum_memory_bytes`.
    pub const fn with_memory_resource(
        mut self,
        requirement: ModelResourceRequirement,
    ) -> Result<Self, ModelDescriptorError> {
        if self.memory_resource.is_some() {
            return Err(ModelDescriptorError::DuplicateModelResourceRole(
                ModelResourceRole::MemoryBytes,
            ));
        }
        if let Some(existing) = self.cpu_resource {
            if existing.resource_id().as_u128() == requirement.resource_id().as_u128() {
                return Err(ModelDescriptorError::DuplicateModelResource {
                    resource_id: requirement.resource_id(),
                    existing_role: ModelResourceRole::CpuThreads,
                    new_role: ModelResourceRole::MemoryBytes,
                });
            }
        }
        if let Some(existing) = self.execution_resource {
            if existing.resource_id().as_u128() == requirement.resource_id().as_u128() {
                return Err(ModelDescriptorError::DuplicateModelResource {
                    resource_id: requirement.resource_id(),
                    existing_role: ModelResourceRole::ExecutionSlot,
                    new_role: ModelResourceRole::MemoryBytes,
                });
            }
        }
        if requirement.units().get() < self.maximum_memory_bytes {
            return Err(ModelDescriptorError::InsufficientMemoryResourceUnits {
                required: self.maximum_memory_bytes,
                declared: requirement.units().get(),
            });
        }
        self.memory_resource = Some(requirement);
        Ok(self)
    }

    /// Requires a finite arbiter-owned execution-slot lease for every inference.
    ///
    /// # Errors
    ///
    /// Rejects a repeated execution role or a resource identity already used
    /// by the CPU or memory role.
    pub const fn with_execution_resource(
        mut self,
        requirement: ModelResourceRequirement,
    ) -> Result<Self, ModelDescriptorError> {
        if self.execution_resource.is_some() {
            return Err(ModelDescriptorError::DuplicateModelResourceRole(
                ModelResourceRole::ExecutionSlot,
            ));
        }
        if let Some(existing) = self.cpu_resource {
            if existing.resource_id().as_u128() == requirement.resource_id().as_u128() {
                return Err(ModelDescriptorError::DuplicateModelResource {
                    resource_id: requirement.resource_id(),
                    existing_role: ModelResourceRole::CpuThreads,
                    new_role: ModelResourceRole::ExecutionSlot,
                });
            }
        }
        if let Some(existing) = self.memory_resource {
            if existing.resource_id().as_u128() == requirement.resource_id().as_u128() {
                return Err(ModelDescriptorError::DuplicateModelResource {
                    resource_id: requirement.resource_id(),
                    existing_role: ModelResourceRole::MemoryBytes,
                    new_role: ModelResourceRole::ExecutionSlot,
                });
            }
        }
        self.execution_resource = Some(requirement);
        Ok(self)
    }

    /// Returns the fixed CPU-thread ceiling.
    #[must_use]
    pub const fn cpu_threads(self) -> NonZeroU16 {
        self.cpu_threads
    }

    /// Returns the CPU-thread resource requirement, when configured.
    #[must_use]
    pub const fn cpu_resource(self) -> Option<ModelResourceRequirement> {
        self.cpu_resource
    }

    /// Returns the declared memory ceiling in bytes.
    #[must_use]
    pub const fn maximum_memory_bytes(self) -> u64 {
        self.maximum_memory_bytes
    }

    /// Returns the RAM or VRAM byte resource requirement, when configured.
    #[must_use]
    pub const fn memory_resource(self) -> Option<ModelResourceRequirement> {
        self.memory_resource
    }

    /// Returns the configured execution target.
    #[must_use]
    pub const fn execution_target_id(self) -> ModelExecutionTargetId {
        self.execution_target_id
    }

    /// Returns the finite execution-resource requirement, when configured.
    #[must_use]
    pub const fn execution_resource(self) -> Option<ModelResourceRequirement> {
        self.execution_resource
    }

    /// Validates that resource evidence authorizes one exact inference window.
    ///
    /// A configured resource must be live when inference is requested and its
    /// exclusive validity interval must cover the full exclusive inference
    /// deadline. An unconfigured model rejects unrelated lease evidence so a
    /// receipt cannot silently retain a substituted resource.
    ///
    /// # Errors
    ///
    /// Returns [`ModelResourceEligibilityError`] for missing, unexpected,
    /// substituted, insufficient, expired, or incoherent lease evidence.
    pub fn validate_execution_resource_lease(
        self,
        execution_id: ExecutionId,
        requested_at: Timestamp,
        deadline: Timestamp,
        lease: Option<ResourceLease>,
    ) -> Result<(), ModelResourceEligibilityError> {
        let leases = match lease {
            Some(lease) => ModelResourceLeaseSet::execution_only(lease),
            None => ModelResourceLeaseSet::default(),
        };
        self.validate_resource_leases(execution_id, requested_at, deadline, &leases)
    }

    /// Validates that a role-indexed lease set has exactly the configured shape.
    ///
    /// This check is useful while constructing immutable eligibility evidence;
    /// ownership and time coverage are checked once the evidence is bound to an
    /// exact inference request.
    ///
    /// # Errors
    ///
    /// Returns [`ModelResourceEligibilityError::MissingLease`] or
    /// [`ModelResourceEligibilityError::UnexpectedLease`] with the exact role.
    pub fn validate_resource_lease_presence(
        self,
        leases: &ModelResourceLeaseSet,
    ) -> Result<(), ModelResourceEligibilityError> {
        Self::validate_role_presence(
            ModelResourceRole::CpuThreads,
            self.cpu_resource,
            leases.cpu(),
        )?;
        Self::validate_role_presence(
            ModelResourceRole::MemoryBytes,
            self.memory_resource,
            leases.memory(),
        )?;
        Self::validate_role_presence(
            ModelResourceRole::ExecutionSlot,
            self.execution_resource,
            leases.execution(),
        )
    }

    /// Validates all configured model resources for one exact inference window.
    ///
    /// CPU threads, RAM or VRAM bytes, and accelerator execution slots are
    /// checked independently while remaining part of one role-indexed evidence
    /// set. Every configured lease must belong to the physical execution, be
    /// live when inference starts, and cover the exclusive deadline.
    ///
    /// # Errors
    ///
    /// Returns [`ModelResourceEligibilityError`] for an invalid request window
    /// or for the first invalid resource in deterministic role order.
    pub fn validate_resource_leases(
        self,
        execution_id: ExecutionId,
        requested_at: Timestamp,
        deadline: Timestamp,
        leases: &ModelResourceLeaseSet,
    ) -> Result<(), ModelResourceEligibilityError> {
        let request_duration = deadline
            .checked_duration_since(requested_at)
            .map_err(ModelResourceEligibilityError::InvalidRequestWindow)?;
        if request_duration.is_zero() {
            return Err(ModelResourceEligibilityError::EmptyRequestWindow);
        }

        Self::validate_role_lease(
            ModelResourceRole::CpuThreads,
            self.cpu_resource,
            leases.cpu(),
            execution_id,
            requested_at,
            deadline,
        )?;
        Self::validate_role_lease(
            ModelResourceRole::MemoryBytes,
            self.memory_resource,
            leases.memory(),
            execution_id,
            requested_at,
            deadline,
        )?;
        Self::validate_role_lease(
            ModelResourceRole::ExecutionSlot,
            self.execution_resource,
            leases.execution(),
            execution_id,
            requested_at,
            deadline,
        )
    }

    fn validate_role_presence(
        role: ModelResourceRole,
        requirement: Option<ModelResourceRequirement>,
        lease: Option<ResourceLease>,
    ) -> Result<(), ModelResourceEligibilityError> {
        match (requirement, lease) {
            (None, None) | (Some(_), Some(_)) => Ok(()),
            (None, Some(_)) => Err(ModelResourceEligibilityError::UnexpectedLease(role)),
            (Some(_), None) => Err(ModelResourceEligibilityError::MissingLease(role)),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn validate_role_lease(
        role: ModelResourceRole,
        requirement: Option<ModelResourceRequirement>,
        lease: Option<ResourceLease>,
        execution_id: ExecutionId,
        requested_at: Timestamp,
        deadline: Timestamp,
    ) -> Result<(), ModelResourceEligibilityError> {
        let (requirement, lease) = match (requirement, lease) {
            (None, None) => return Ok(()),
            (None, Some(_)) => return Err(ModelResourceEligibilityError::UnexpectedLease(role)),
            (Some(_), None) => return Err(ModelResourceEligibilityError::MissingLease(role)),
            (Some(requirement), Some(lease)) => (requirement, lease),
        };

        if lease.resource_id() != requirement.resource_id() {
            return Err(ModelResourceEligibilityError::ResourceMismatch {
                role,
                expected: requirement.resource_id(),
                actual: lease.resource_id(),
            });
        }
        if lease.generation() != requirement.generation() {
            return Err(ModelResourceEligibilityError::GenerationMismatch {
                role,
                expected: requirement.generation(),
                actual: lease.generation(),
            });
        }
        if lease.units().get() < requirement.units().get() {
            return Err(ModelResourceEligibilityError::InsufficientUnits {
                role,
                required: requirement.units(),
                actual: lease.units(),
            });
        }
        if lease.execution_id() != execution_id {
            return Err(ModelResourceEligibilityError::ExecutionMismatch {
                role,
                expected: execution_id,
                actual: lease.execution_id(),
            });
        }
        if !lease
            .is_live_at(requested_at)
            .map_err(|error| ModelResourceEligibilityError::InvalidLeaseTime { role, error })?
        {
            return Err(ModelResourceEligibilityError::ExpiredAtRequest(role));
        }
        match lease.valid_until().checked_duration_since(deadline) {
            Ok(_) => Ok(()),
            Err(TimeError::BeforeStart { .. }) => {
                Err(ModelResourceEligibilityError::ExpiresBeforeDeadline(role))
            }
            Err(error) => Err(ModelResourceEligibilityError::InvalidLeaseCoverage { role, error }),
        }
    }
}

/// Failure to bind finite resource admission to an exact model inference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelResourceEligibilityError {
    /// The model requires a lease but no lease evidence was supplied.
    MissingLease(ModelResourceRole),
    /// A model without a resource requirement received unrelated evidence.
    UnexpectedLease(ModelResourceRole),
    /// The lease names another resource registration.
    ResourceMismatch {
        /// Semantic resource role being checked.
        role: ModelResourceRole,
        /// Resource declared by the model descriptor.
        expected: ResourceId,
        /// Resource carried by the supplied lease.
        actual: ResourceId,
    },
    /// The lease belongs to a stale or different registration generation.
    GenerationMismatch {
        /// Semantic resource role being checked.
        role: ModelResourceRole,
        /// Generation declared by the model descriptor.
        expected: ResourceGeneration,
        /// Generation carried by the supplied lease.
        actual: ResourceGeneration,
    },
    /// The lease reserves fewer units than the model requires.
    InsufficientUnits {
        /// Semantic resource role being checked.
        role: ModelResourceRole,
        /// Minimum units declared by the model descriptor.
        required: ResourceCapacity,
        /// Units carried by the supplied lease.
        actual: ResourceCapacity,
    },
    /// The lease belongs to another physical execution.
    ExecutionMismatch {
        /// Semantic resource role being checked.
        role: ModelResourceRole,
        /// Execution that owns the inference request.
        expected: ExecutionId,
        /// Execution carried by the supplied lease.
        actual: ExecutionId,
    },
    /// The request instant could not be compared with the lease grant.
    InvalidLeaseTime {
        /// Semantic resource role being checked.
        role: ModelResourceRole,
        /// Incoherent timestamp relation.
        error: ResourceLeaseError,
    },
    /// The lease had already reached its exclusive expiry at request time.
    ExpiredAtRequest(ModelResourceRole),
    /// The lease expires before the inference's exclusive deadline.
    ExpiresBeforeDeadline(ModelResourceRole),
    /// Lease expiry and inference deadline use incomparable clocks.
    InvalidLeaseCoverage {
        /// Semantic resource role being checked.
        role: ModelResourceRole,
        /// Incoherent timestamp relation.
        error: TimeError,
    },
    /// Request and deadline were reversed or used incomparable clocks.
    InvalidRequestWindow(TimeError),
    /// Request and deadline described an empty inference window.
    EmptyRequestWindow,
}

impl fmt::Display for ModelResourceEligibilityError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingLease(role) => {
                write!(formatter, "model {role:?} resource lease is missing")
            }
            Self::UnexpectedLease(role) => write!(
                formatter,
                "model received an undeclared {role:?} resource lease"
            ),
            Self::ResourceMismatch {
                role,
                expected,
                actual,
            } => write!(
                formatter,
                "model {role:?} resource mismatch: expected {expected}, got {actual}"
            ),
            Self::GenerationMismatch {
                role,
                expected,
                actual,
            } => write!(
                formatter,
                "model {role:?} resource generation mismatch: expected {}, got {}",
                expected.get(),
                actual.get()
            ),
            Self::InsufficientUnits {
                role,
                required,
                actual,
            } => write!(
                formatter,
                "model {role:?} resource has {} units but requires {}",
                actual.get(),
                required.get()
            ),
            Self::ExecutionMismatch {
                role,
                expected,
                actual,
            } => write!(
                formatter,
                "model {role:?} resource belongs to {actual}, not {expected}"
            ),
            Self::InvalidLeaseTime { role, error } => {
                write!(
                    formatter,
                    "model {role:?} resource time is invalid: {error}"
                )
            }
            Self::ExpiredAtRequest(role) => {
                write!(
                    formatter,
                    "model {role:?} resource expired before inference"
                )
            }
            Self::ExpiresBeforeDeadline(role) => {
                write!(
                    formatter,
                    "model {role:?} resource does not cover inference deadline"
                )
            }
            Self::InvalidLeaseCoverage { role, error } => write!(
                formatter,
                "model {role:?} resource coverage is invalid: {error}"
            ),
            Self::InvalidRequestWindow(error) => {
                write!(
                    formatter,
                    "model inference resource window is invalid: {error}"
                )
            }
            Self::EmptyRequestWindow => {
                formatter.write_str("model inference resource window must be non-empty")
            }
        }
    }
}

impl Error for ModelResourceEligibilityError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidLeaseTime { error, .. } => Some(error),
            Self::InvalidLeaseCoverage { error, .. } | Self::InvalidRequestWindow(error) => {
                Some(error)
            }
            Self::MissingLease(_)
            | Self::UnexpectedLease(_)
            | Self::ResourceMismatch { .. }
            | Self::GenerationMismatch { .. }
            | Self::InsufficientUnits { .. }
            | Self::ExecutionMismatch { .. }
            | Self::ExpiredAtRequest(_)
            | Self::ExpiresBeforeDeadline(_)
            | Self::EmptyRequestWindow => None,
        }
    }
}

/// Deterministic rule policy selected when model evidence is unusable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ModelFallback {
    policy_id: PolicyId,
}

impl ModelFallback {
    /// Declares one exact fallback policy identity.
    #[must_use]
    pub const fn new(policy_id: PolicyId) -> Self {
        Self { policy_id }
    }

    /// Returns the declared fallback policy identity.
    #[must_use]
    pub const fn policy_id(self) -> PolicyId {
        self.policy_id
    }
}

/// Immutable identity and bounds of one managed model revision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ModelDescriptor {
    artifact_digest: ModelArtifactDigest,
    backend_id: ModelBackendId,
    fallback: ModelFallback,
    latency: ModelLatencyContract,
    maximum_input_bytes: u64,
    maximum_output_bytes: u64,
    model_id: ModelId,
    policy_contract_revision: u32,
    policy_id: PolicyId,
    requirements: ModelRuntimeRequirements,
    revision: ModelRevision,
}

impl ModelDescriptor {
    /// Creates immutable model discovery and execution metadata.
    ///
    /// # Errors
    ///
    /// Rejects zero buffer bounds, a zero policy-contract revision, or a
    /// learned policy that declares itself as its fallback.
    #[allow(clippy::too_many_arguments)]
    pub const fn new(
        model_id: ModelId,
        revision: ModelRevision,
        artifact_digest: ModelArtifactDigest,
        backend_id: ModelBackendId,
        policy_id: PolicyId,
        maximum_input_bytes: u64,
        maximum_output_bytes: u64,
        policy_contract_revision: u32,
        latency: ModelLatencyContract,
        requirements: ModelRuntimeRequirements,
        fallback: ModelFallback,
    ) -> Result<Self, ModelDescriptorError> {
        if maximum_input_bytes == 0 {
            return Err(ModelDescriptorError::ZeroMaximumInputBytes);
        }
        if maximum_output_bytes == 0 {
            return Err(ModelDescriptorError::ZeroMaximumOutputBytes);
        }
        if policy_contract_revision == 0 {
            return Err(ModelDescriptorError::ZeroPolicyContractRevision);
        }
        if policy_id.as_u128() == fallback.policy_id().as_u128() {
            return Err(ModelDescriptorError::RecursiveFallback);
        }
        Ok(Self {
            artifact_digest,
            backend_id,
            fallback,
            latency,
            maximum_input_bytes,
            maximum_output_bytes,
            model_id,
            policy_contract_revision,
            policy_id,
            requirements,
            revision,
        })
    }

    /// Returns the model identity.
    #[must_use]
    pub const fn model_id(self) -> ModelId {
        self.model_id
    }
    /// Returns the immutable model revision.
    #[must_use]
    pub const fn revision(self) -> ModelRevision {
        self.revision
    }
    /// Returns the artifact content digest.
    #[must_use]
    pub const fn artifact_digest(self) -> ModelArtifactDigest {
        self.artifact_digest
    }
    /// Returns the configured backend identity.
    #[must_use]
    pub const fn backend_id(self) -> ModelBackendId {
        self.backend_id
    }
    /// Returns the learned-policy identity.
    #[must_use]
    pub const fn policy_id(self) -> PolicyId {
        self.policy_id
    }
    /// Returns the maximum encoded input bytes.
    #[must_use]
    pub const fn maximum_input_bytes(self) -> u64 {
        self.maximum_input_bytes
    }
    /// Returns the maximum encoded output bytes.
    #[must_use]
    pub const fn maximum_output_bytes(self) -> u64 {
        self.maximum_output_bytes
    }
    /// Returns the motion-policy contract revision.
    #[must_use]
    pub const fn policy_contract_revision(self) -> u32 {
        self.policy_contract_revision
    }
    /// Returns the inference latency contract.
    #[must_use]
    pub const fn latency(self) -> ModelLatencyContract {
        self.latency
    }
    /// Returns the declarative runtime requirements.
    #[must_use]
    pub const fn requirements(self) -> ModelRuntimeRequirements {
        self.requirements
    }
    /// Returns the deterministic fallback declaration.
    #[must_use]
    pub const fn fallback(self) -> ModelFallback {
        self.fallback
    }
}

/// Invalid immutable model metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelDescriptorError {
    /// The input byte ceiling was zero.
    ZeroMaximumInputBytes,
    /// The output byte ceiling was zero.
    ZeroMaximumOutputBytes,
    /// The inference-duration ceiling was zero.
    ZeroMaximumInferenceDuration,
    /// The memory ceiling was zero.
    ZeroMaximumMemoryBytes,
    /// CPU resource units were below the declared logical thread ceiling.
    InsufficientCpuResourceUnits {
        /// Minimum logical CPU threads declared by the model.
        required: u64,
        /// Resource units reserved by the requirement.
        declared: u64,
    },
    /// Memory resource units were below the declared byte ceiling.
    InsufficientMemoryResourceUnits {
        /// Minimum RAM or VRAM bytes declared by the model.
        required: u64,
        /// Resource units reserved by the requirement.
        declared: u64,
    },
    /// One semantic model-resource role was configured more than once.
    DuplicateModelResourceRole(ModelResourceRole),
    /// One resource identity was assigned to two different model roles.
    DuplicateModelResource {
        /// Reused resource identity.
        resource_id: ResourceId,
        /// Role configured first.
        existing_role: ModelResourceRole,
        /// Role rejected while being configured.
        new_role: ModelResourceRole,
    },
    /// Policy contract revision zero is reserved.
    ZeroPolicyContractRevision,
    /// The learned policy recursively declared itself as fallback.
    RecursiveFallback,
}

impl fmt::Display for ModelDescriptorError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroMaximumInputBytes => {
                formatter.write_str("model input bound must be non-zero")
            }
            Self::ZeroMaximumOutputBytes => {
                formatter.write_str("model output bound must be non-zero")
            }
            Self::ZeroMaximumInferenceDuration => {
                formatter.write_str("model inference duration must be non-zero")
            }
            Self::ZeroMaximumMemoryBytes => {
                formatter.write_str("model memory bound must be non-zero")
            }
            Self::InsufficientCpuResourceUnits { required, declared } => write!(
                formatter,
                "model CPU reservation is {declared} units but requires {required}"
            ),
            Self::InsufficientMemoryResourceUnits { required, declared } => write!(
                formatter,
                "model memory reservation is {declared} bytes but requires {required}"
            ),
            Self::DuplicateModelResourceRole(role) => {
                write!(
                    formatter,
                    "model resource role {role:?} is already configured"
                )
            }
            Self::DuplicateModelResource {
                resource_id,
                existing_role,
                new_role,
            } => write!(
                formatter,
                "model resource {resource_id} is already assigned to {existing_role:?} and cannot also serve {new_role:?}"
            ),
            Self::ZeroPolicyContractRevision => {
                formatter.write_str("model policy contract revision must be non-zero")
            }
            Self::RecursiveFallback => {
                formatter.write_str("model policy cannot be its own fallback")
            }
        }
    }
}

impl Error for ModelDescriptorError {}
