//! Strict conversion for the versioned public Agent edge schema.

mod context;
pub use context::{
    AGENT_CONTEXT_QUERY_VERSION, AgentContextQueryRejected, AgentContextQueryRequest,
    AgentContextQueryResponse, AgentContextRejectionCode, AgentContextWireError,
    MAX_AGENT_CONTEXT_QUERY_BYTES, decode_agent_context_query, decode_agent_context_rejected,
    decode_agent_context_response, encode_agent_context_query, encode_agent_context_rejected,
    encode_agent_context_response,
};

mod memory;
pub use memory::{
    AGENT_MEMORY_QUERY_VERSION, AgentMemoryQueryRejected, AgentMemoryQueryRequest,
    AgentMemoryQueryResponse, AgentMemoryReadCompletion, AgentMemoryReadHealth,
    AgentMemoryRejectionCode, AgentMemoryWireError, MAX_AGENT_MEMORY_QUERY_BYTES,
    MAX_AGENT_MEMORY_READS, decode_agent_memory_query, decode_agent_memory_rejected,
    decode_agent_memory_response, encode_agent_memory_query, encode_agent_memory_rejected,
    encode_agent_memory_response,
};
mod task;
pub use task::{
    AGENT_TASK_DECLARATION_VERSION, AgentTaskError, MAX_AGENT_TASK_DECLARATION_BYTES,
    decode_agent_task_declaration, encode_agent_task_declaration,
};

use std::{error::Error, fmt};

use kinetra_core::{
    CancellationSupport, CapabilityDescriptor, CapabilityId, ClockDomain, ClockId, ClockKind,
    CorrelationId, ExecutionId, FrameId, GripperForce, GripperIntent, GripperValueError,
    GripperWidth, InvocationId, LifecycleState, MotionValueError, OperatingMode, PlanarPose,
    PrincipalId, SessionId, SkillDescriptor, SkillId, SkillProgressVersion, SkillRequirementLimit,
    SkillRevision, SkillRevisionError, SkillRunOutcome, SkillRunPhase, SkillRunProgress,
    SkillRunReceipt, StateSourceId, StateVersion, TimeError, Timestamp, WorldEntityClass,
    WorldEntityConfidence, WorldEntityGeometry, WorldEntityId, WorldEntityRecord,
    WorldEntitySelection, WorldEntityValueError, WorldMotionIntent, WorldMotionIntentError,
    WorldSceneRevision,
};

use crate::{CapabilityDigest, CapabilityManifestSnapshot, agent_wire};

/// Minimum client nonce length accepted at session opening.
pub const MIN_AGENT_NONCE_BYTES: usize = 16;
/// Maximum client nonce length accepted at session opening.
pub const MAX_AGENT_NONCE_BYTES: usize = 64;

/// Typed argument set accepted by the initial public Agent invocation schema.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AgentInvocationArguments {
    /// Move a planar base to a validated pose.
    MotionMoveTo(PlanarPose),
    /// Move to the exact selected point landmark; runtime rechecks accepted evidence.
    WorldMoveTo(WorldEntitySelection),
    /// Issue a semantic gripper goal without actuator scope.
    Gripper(GripperIntent),
}

/// A session-bound, typed skill invocation request.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AgentInvocationRequest {
    session_id: SessionId,
    invocation_id: InvocationId,
    correlation_id: CorrelationId,
    skill_id: SkillId,
    revision: SkillRevision,
    requested_at: Timestamp,
    deadline: Timestamp,
    arguments: AgentInvocationArguments,
}

/// Public progress phase projection that intentionally omits internal child
/// execution identities.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AgentInvocationPhase {
    /// No child is active and the next step may be admitted.
    Ready,
    /// A primary child is active.
    Executing,
    /// Recovery is awaiting admission.
    RecoveryPending,
    /// A recovery child is active.
    Recovering,
    /// Future admission is closed while settlement is awaited.
    Cancelling,
    /// All primary work completed successfully.
    Succeeded,
    /// A primary failed and execution stopped.
    Failed,
    /// Recovery completed successfully.
    FailedRecovered,
    /// Recovery failed in a known safe state.
    RecoveryFailed,
    /// Owner-requested cancellation settled safely.
    Cancelled,
    /// Session lease expiry settled safely.
    LeaseExpired,
    /// Invocation deadline was reached.
    DeadlineReached,
    /// Physical state is uncertain.
    NeedsIntervention,
}

/// Accepted invocation envelope exposed to an Agent adapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AgentInvocationAccepted {
    session_id: SessionId,
    invocation_id: InvocationId,
    execution_id: ExecutionId,
    accepted_at: Timestamp,
}

impl AgentInvocationAccepted {
    /// Creates an identity-checked accepted envelope.
    ///
    /// # Errors
    ///
    /// Returns [`AgentProtocolError::ZeroIdentifier`] for a zero identity.
    pub fn new(
        session_id: SessionId,
        invocation_id: InvocationId,
        execution_id: ExecutionId,
        accepted_at: Timestamp,
    ) -> Result<Self, AgentProtocolError> {
        ensure_non_zero(session_id.as_u128(), "session_id")?;
        ensure_non_zero(invocation_id.as_u128(), "invocation_id")?;
        ensure_non_zero(execution_id.as_u128(), "execution_id")?;
        Ok(Self {
            session_id,
            invocation_id,
            execution_id,
            accepted_at,
        })
    }

    /// Returns the owning session.
    #[must_use]
    pub const fn session_id(self) -> SessionId {
        self.session_id
    }
    /// Returns the invocation identity.
    #[must_use]
    pub const fn invocation_id(self) -> InvocationId {
        self.invocation_id
    }
    /// Returns the runtime-derived execution identity.
    #[must_use]
    pub const fn execution_id(self) -> ExecutionId {
        self.execution_id
    }
    /// Returns when admission was accepted.
    #[must_use]
    pub const fn accepted_at(self) -> Timestamp {
        self.accepted_at
    }
}

/// Public bounded progress projection for one invocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AgentInvocationProgress {
    session_id: SessionId,
    invocation_id: InvocationId,
    execution_id: ExecutionId,
    version: SkillProgressVersion,
    observed_at: Timestamp,
    phase: AgentInvocationPhase,
}

/// Public terminal rejection for one invocation that never entered execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AgentInvocationRejected {
    session_id: SessionId,
    invocation_id: InvocationId,
    code: AgentRejectionCode,
    rejected_at: Timestamp,
}

impl AgentInvocationRejected {
    /// Creates an identity-checked admission rejection.
    ///
    /// # Errors
    ///
    /// Returns [`AgentProtocolError::ZeroIdentifier`] for a zero session or
    /// invocation identity.
    pub fn new(
        session_id: SessionId,
        invocation_id: InvocationId,
        code: AgentRejectionCode,
        rejected_at: Timestamp,
    ) -> Result<Self, AgentProtocolError> {
        ensure_non_zero(session_id.as_u128(), "session_id")?;
        ensure_non_zero(invocation_id.as_u128(), "invocation_id")?;
        Ok(Self {
            session_id,
            invocation_id,
            code,
            rejected_at,
        })
    }

    /// Returns the owning session.
    #[must_use]
    pub const fn session_id(self) -> SessionId {
        self.session_id
    }

    /// Returns the rejected invocation identity.
    #[must_use]
    pub const fn invocation_id(self) -> InvocationId {
        self.invocation_id
    }

    /// Returns the bounded admission rejection code.
    #[must_use]
    pub const fn code(self) -> AgentRejectionCode {
        self.code
    }

    /// Returns when rejection became authoritative.
    #[must_use]
    pub const fn rejected_at(self) -> Timestamp {
        self.rejected_at
    }
}

impl AgentInvocationProgress {
    /// Creates an identity-checked public progress envelope.
    ///
    /// # Errors
    ///
    /// Returns [`AgentProtocolError::ZeroIdentifier`] for a zero identity.
    pub fn new(
        session_id: SessionId,
        invocation_id: InvocationId,
        execution_id: ExecutionId,
        version: SkillProgressVersion,
        observed_at: Timestamp,
        phase: AgentInvocationPhase,
    ) -> Result<Self, AgentProtocolError> {
        ensure_non_zero(session_id.as_u128(), "session_id")?;
        ensure_non_zero(invocation_id.as_u128(), "invocation_id")?;
        ensure_non_zero(execution_id.as_u128(), "execution_id")?;
        Ok(Self {
            session_id,
            invocation_id,
            execution_id,
            version,
            observed_at,
            phase,
        })
    }

    /// Projects trusted runtime progress while deliberately hiding child scope.
    ///
    /// # Errors
    ///
    /// Returns [`AgentProtocolError::ZeroIdentifier`] when the runtime
    /// evidence contains an invalid public identity.
    pub fn from_runtime(
        session_id: SessionId,
        progress: SkillRunProgress,
    ) -> Result<Self, AgentProtocolError> {
        Self::new(
            session_id,
            progress.invocation_id(),
            progress.root_execution_id(),
            progress.version(),
            progress.observed_at(),
            AgentInvocationPhase::from_runtime(progress.phase()),
        )
    }

    /// Returns the owning session.
    #[must_use]
    pub const fn session_id(self) -> SessionId {
        self.session_id
    }
    /// Returns the invocation identity.
    #[must_use]
    pub const fn invocation_id(self) -> InvocationId {
        self.invocation_id
    }
    /// Returns the opaque runtime execution identity.
    #[must_use]
    pub const fn execution_id(self) -> ExecutionId {
        self.execution_id
    }
    /// Returns the monotonic progress version.
    #[must_use]
    pub const fn version(self) -> SkillProgressVersion {
        self.version
    }
    /// Returns the authoritative observation time.
    #[must_use]
    pub const fn observed_at(self) -> Timestamp {
        self.observed_at
    }
    /// Returns the public phase projection.
    #[must_use]
    pub const fn phase(self) -> AgentInvocationPhase {
        self.phase
    }
}

impl AgentInvocationPhase {
    fn from_runtime(phase: SkillRunPhase) -> Self {
        match phase {
            SkillRunPhase::Ready => Self::Ready,
            SkillRunPhase::Executing { .. } => Self::Executing,
            SkillRunPhase::RecoveryPending { .. } => Self::RecoveryPending,
            SkillRunPhase::Recovering { .. } => Self::Recovering,
            SkillRunPhase::Cancelling { .. } => Self::Cancelling,
            SkillRunPhase::Succeeded => Self::Succeeded,
            SkillRunPhase::Failed => Self::Failed,
            SkillRunPhase::FailedRecovered => Self::FailedRecovered,
            SkillRunPhase::RecoveryFailed => Self::RecoveryFailed,
            SkillRunPhase::Cancelled => Self::Cancelled,
            SkillRunPhase::LeaseExpired => Self::LeaseExpired,
            SkillRunPhase::DeadlineReached => Self::DeadlineReached,
            SkillRunPhase::NeedsIntervention => Self::NeedsIntervention,
        }
    }
}

/// Public terminal receipt projection for one invocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AgentInvocationReceipt {
    session_id: SessionId,
    invocation_id: InvocationId,
    execution_id: ExecutionId,
    outcome: SkillRunOutcome,
    terminal_at: Timestamp,
    completed_primary_steps: u64,
}

impl AgentInvocationReceipt {
    /// Projects a trusted receipt without exporting its child ledger.
    ///
    /// # Errors
    ///
    /// Returns [`AgentProtocolError::ZeroIdentifier`] for a zero identity.
    pub fn from_runtime(
        session_id: SessionId,
        receipt: &SkillRunReceipt,
    ) -> Result<Self, AgentProtocolError> {
        Self::new(
            session_id,
            receipt.invocation_id(),
            receipt.root_execution_id(),
            receipt.outcome(),
            receipt.terminal_at(),
            receipt.completed_primary_steps().get() as u64,
        )
    }

    /// Creates an identity-checked terminal receipt projection.
    ///
    /// # Errors
    ///
    /// Returns [`AgentProtocolError::ZeroIdentifier`] for a zero identity.
    pub fn new(
        session_id: SessionId,
        invocation_id: InvocationId,
        execution_id: ExecutionId,
        outcome: SkillRunOutcome,
        terminal_at: Timestamp,
        completed_primary_steps: u64,
    ) -> Result<Self, AgentProtocolError> {
        ensure_non_zero(session_id.as_u128(), "session_id")?;
        ensure_non_zero(invocation_id.as_u128(), "invocation_id")?;
        ensure_non_zero(execution_id.as_u128(), "execution_id")?;
        Ok(Self {
            session_id,
            invocation_id,
            execution_id,
            outcome,
            terminal_at,
            completed_primary_steps,
        })
    }

    /// Returns the owning session.
    #[must_use]
    pub const fn session_id(self) -> SessionId {
        self.session_id
    }
    /// Returns the invocation identity.
    #[must_use]
    pub const fn invocation_id(self) -> InvocationId {
        self.invocation_id
    }
    /// Returns the opaque runtime execution identity.
    #[must_use]
    pub const fn execution_id(self) -> ExecutionId {
        self.execution_id
    }
    /// Returns the terminal outcome.
    #[must_use]
    pub const fn outcome(self) -> SkillRunOutcome {
        self.outcome
    }
    /// Returns when the invocation became terminal.
    #[must_use]
    pub const fn terminal_at(self) -> Timestamp {
        self.terminal_at
    }
    /// Returns the verified completed-primary count.
    #[must_use]
    pub const fn completed_primary_steps(self) -> u64 {
        self.completed_primary_steps
    }
}

impl AgentInvocationRequest {
    /// Validates the identity, deadline window, and typed arguments.
    ///
    /// # Errors
    ///
    /// Returns [`AgentProtocolError`] when an identity is zero, the revision is
    /// zero, the time window is empty, or an argument is invalid.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        session_id: SessionId,
        invocation_id: InvocationId,
        correlation_id: CorrelationId,
        skill_id: SkillId,
        revision: SkillRevision,
        requested_at: Timestamp,
        deadline: Timestamp,
        arguments: AgentInvocationArguments,
    ) -> Result<Self, AgentProtocolError> {
        ensure_non_zero(session_id.as_u128(), "session_id")?;
        ensure_non_zero(invocation_id.as_u128(), "invocation_id")?;
        ensure_non_zero(correlation_id.as_u128(), "correlation_id")?;
        ensure_non_zero(skill_id.as_u128(), "skill_id")?;
        ensure_non_empty_window(requested_at, deadline)?;
        if let AgentInvocationArguments::WorldMoveTo(selection) = arguments {
            ensure_non_zero(
                selection.record().entity_id().as_u128(),
                "world_move_to.entity_id",
            )?;
            ensure_non_zero(
                selection.record().source().as_u128(),
                "world_move_to.source_id",
            )?;
            ensure_non_zero(
                selection.record().geometry().pose().frame().as_u128(),
                "world_move_to.frame_id",
            )?;
            WorldMotionIntent::new(selection).map_err(AgentProtocolError::InvalidWorldMotion)?;
            if selection
                .record()
                .is_stale_at(requested_at)
                .map_err(AgentProtocolError::InvalidTime)?
            {
                return Err(AgentProtocolError::InvalidArgument(
                    "expired World selection",
                ));
            }
            selection
                .record()
                .valid_until()
                .checked_duration_since(deadline)
                .map_err(AgentProtocolError::InvalidTime)?;
        }
        Ok(Self {
            session_id,
            invocation_id,
            correlation_id,
            skill_id,
            revision,
            requested_at,
            deadline,
            arguments,
        })
    }

    /// Returns the session owning the invocation.
    #[must_use]
    pub const fn session_id(self) -> SessionId {
        self.session_id
    }
    /// Returns the external invocation identity.
    #[must_use]
    pub const fn invocation_id(self) -> InvocationId {
        self.invocation_id
    }
    /// Returns the request correlation identity.
    #[must_use]
    pub const fn correlation_id(self) -> CorrelationId {
        self.correlation_id
    }
    /// Returns the requested skill identity.
    #[must_use]
    pub const fn skill_id(self) -> SkillId {
        self.skill_id
    }
    /// Returns the immutable skill revision.
    #[must_use]
    pub const fn revision(self) -> SkillRevision {
        self.revision
    }
    /// Returns when the request was created.
    #[must_use]
    pub const fn requested_at(self) -> Timestamp {
        self.requested_at
    }
    /// Returns the exclusive invocation deadline.
    #[must_use]
    pub const fn deadline(self) -> Timestamp {
        self.deadline
    }
    /// Returns the validated typed arguments.
    #[must_use]
    pub const fn arguments(self) -> AgentInvocationArguments {
        self.arguments
    }
}

/// Semantic capability projection safe for an Agent-facing transport.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AgentCapabilityDescriptor {
    capability_id: CapabilityId,
    required_lifecycle: LifecycleState,
    required_mode: OperatingMode,
    requires_configuration: bool,
}

impl AgentCapabilityDescriptor {
    /// Projects a private capability descriptor without its device identity.
    #[must_use]
    pub const fn from_descriptor(descriptor: CapabilityDescriptor) -> Self {
        Self {
            capability_id: descriptor.capability_id(),
            required_lifecycle: descriptor.required_lifecycle(),
            required_mode: descriptor.required_mode(),
            requires_configuration: descriptor.requires_configuration(),
        }
    }

    /// Returns the semantic capability identity.
    #[must_use]
    pub const fn capability_id(self) -> CapabilityId {
        self.capability_id
    }

    /// Returns the required lifecycle state.
    #[must_use]
    pub const fn required_lifecycle(self) -> LifecycleState {
        self.required_lifecycle
    }

    /// Returns the required operating mode.
    #[must_use]
    pub const fn required_mode(self) -> OperatingMode {
        self.required_mode
    }

    /// Returns whether configuration evidence is required.
    #[must_use]
    pub const fn requires_configuration(self) -> bool {
        self.requires_configuration
    }
}

/// Trusted route argument family advertised to an Agent. This grants no authority.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentSkillArguments {
    /// An explicit planar target.
    MotionMoveTo,
    /// A typed gripper command.
    GripperCommand,
    /// A complete, fresh point-landmark selection under configured limits.
    WorldMoveTo(AgentWorldMotionProfile),
}

/// Public description of trusted World point-landmark acceptance limits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AgentWorldMotionProfile {
    control_frame: FrameId,
    minimum_confidence: WorldEntityConfidence,
}

// Confidence is a validated finite [0, 1] value, so equality is reflexive.
impl Eq for AgentWorldMotionProfile {}

impl AgentWorldMotionProfile {
    /// Creates discovery metadata with a non-zero frame and validated confidence.
    ///
    /// # Errors
    /// Returns [`AgentProtocolError::ZeroIdentifier`] for the reserved zero frame.
    pub fn new(
        control_frame: FrameId,
        minimum_confidence: WorldEntityConfidence,
    ) -> Result<Self, AgentProtocolError> {
        ensure_non_zero(control_frame.as_u128(), "control_frame_id")?;
        Ok(Self {
            control_frame,
            minimum_confidence,
        })
    }

    /// Returns the required frame. The route performs no implicit conversion.
    #[must_use]
    pub const fn control_frame(self) -> FrameId {
        self.control_frame
    }

    /// Returns the confidence threshold rechecked by the trusted owner.
    #[must_use]
    pub const fn minimum_confidence(self) -> WorldEntityConfidence {
        self.minimum_confidence
    }
}

/// Bounded Agent-safe semantic capability and skill snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentCapabilitySnapshot {
    capabilities: Box<[AgentCapabilityDescriptor]>,
    digest: CapabilityDigest,
    skills: Box<[SkillDescriptor]>,
    arguments: Box<[Option<AgentSkillArguments>]>,
}

impl AgentCapabilitySnapshot {
    /// Projects a validated private manifest into an Agent-safe view.
    #[must_use]
    pub fn from_manifest(manifest: &CapabilityManifestSnapshot) -> Self {
        let capabilities = manifest
            .capabilities()
            .iter()
            .copied()
            .map(AgentCapabilityDescriptor::from_descriptor)
            .collect::<Vec<_>>()
            .into_boxed_slice();
        Self {
            capabilities,
            digest: manifest.digest(),
            skills: manifest.skills().to_vec().into_boxed_slice(),
            arguments: vec![None; manifest.skills().len()].into_boxed_slice(),
        }
    }

    /// Replaces route descriptions with trusted, canonically ordered skill metadata.
    ///
    /// The private-manifest digest is unchanged: it covers domain descriptors,
    /// not these local route limits. Metadata is informational, never authority.
    /// Construction is bounded by the compiled skill limit and occurs outside
    /// the control path. Omitted skills advertise no invocable argument family.
    ///
    /// # Errors
    /// Returns [`AgentProtocolError`] for too many, duplicate, unsorted or unknown skills.
    pub fn with_skill_arguments(
        mut self,
        values: &[(SkillId, AgentSkillArguments)],
    ) -> Result<Self, AgentProtocolError> {
        if values.len() > crate::MAX_CAPABILITY_MANIFEST_SKILLS {
            return Err(AgentProtocolError::InvalidArgument("skill argument count"));
        }
        self.arguments.fill(None);
        let mut previous = None;
        for &(skill, arguments) in values {
            ensure_non_zero(skill.as_u128(), "skill_id")?;
            if previous.is_some_and(|id| id >= skill) {
                return Err(AgentProtocolError::InvalidArgument(
                    "skill argument order or duplicate",
                ));
            }
            let index = self
                .skills
                .binary_search_by_key(&skill, SkillDescriptor::skill_id)
                .map_err(|_| AgentProtocolError::InvalidArgument("unknown routed skill"))?;
            self.arguments[index] = Some(arguments);
            previous = Some(skill);
        }
        Ok(self)
    }

    /// Returns the trusted route argument family, or none for an unrouted skill.
    #[must_use]
    pub fn arguments_for(&self, skill: SkillId) -> Option<AgentSkillArguments> {
        self.skills
            .binary_search_by_key(&skill, SkillDescriptor::skill_id)
            .ok()
            .and_then(|index| self.arguments[index])
    }

    /// Returns the worker-proven full-manifest digest.
    #[must_use]
    pub const fn digest(&self) -> CapabilityDigest {
        self.digest
    }

    /// Returns semantic capabilities without device identities.
    #[must_use]
    pub fn capabilities(&self) -> &[AgentCapabilityDescriptor] {
        &self.capabilities
    }

    /// Returns bounded skill descriptors and their semantic dependencies.
    #[must_use]
    pub fn skills(&self) -> &[SkillDescriptor] {
        &self.skills
    }
}

/// Decodes and validates an Agent-facing capability snapshot.
///
/// The returned session identity is kept separate because the semantic
/// snapshot itself is reusable across a session renewal. Device identities are
/// intentionally absent from this public projection; validation therefore
/// focuses on bounded counts, canonical ordering, non-zero IDs, enum values,
/// requirement references, and the advertised digest shape.
///
/// # Errors
///
/// Returns [`AgentProtocolError`] when the snapshot is malformed or exceeds a
/// compiled bound.
///
/// # Panics
///
/// This function does not panic for caller-controlled input. The internal
/// requirement-limit construction is backed by a non-zero compile-time
/// protocol bound.
pub fn decode_agent_capability_snapshot(
    value: agent_wire::CapabilitySnapshot,
) -> Result<(SessionId, AgentCapabilitySnapshot), AgentProtocolError> {
    let session_id = SessionId::from_u128(parse_id(&value.session_id, "session_id")?);
    if session_id.as_u128() == 0 {
        return Err(AgentProtocolError::ZeroSession);
    }
    if value.capability_digest.len() != 32 {
        return Err(AgentProtocolError::DigestLength(
            value.capability_digest.len(),
        ));
    }
    if value.capabilities.len() > crate::MAX_CAPABILITY_MANIFEST_CAPABILITIES {
        return Err(AgentProtocolError::InvalidArgument("capability count"));
    }
    if value.skills.len() > crate::MAX_CAPABILITY_MANIFEST_SKILLS {
        return Err(AgentProtocolError::InvalidArgument("skill count"));
    }

    let mut capabilities = Vec::with_capacity(value.capabilities.len());
    for descriptor in value.capabilities {
        let capability_id =
            CapabilityId::from_u128(parse_id(&descriptor.capability_id, "capability_id")?);
        ensure_non_zero(capability_id.as_u128(), "capability_id")?;
        let required_lifecycle = decode_lifecycle(descriptor.required_lifecycle)?;
        let required_mode = decode_mode(descriptor.required_mode)?;
        if capabilities
            .last()
            .is_some_and(|previous: &AgentCapabilityDescriptor| {
                previous.capability_id() >= capability_id
            })
        {
            return Err(AgentProtocolError::InvalidArgument(
                "capability order or duplicate",
            ));
        }
        capabilities.push(AgentCapabilityDescriptor {
            capability_id,
            required_lifecycle,
            required_mode,
            requires_configuration: descriptor.requires_configuration,
        });
    }

    let requirement_limit = SkillRequirementLimit::new(crate::MAX_CAPABILITY_MANIFEST_REQUIREMENTS)
        .expect("compiled Agent requirement bound is non-zero");
    let mut skills = Vec::with_capacity(value.skills.len());
    let mut arguments = Vec::with_capacity(value.skills.len());
    for descriptor in value.skills {
        let skill_id = SkillId::from_u128(parse_id(&descriptor.skill_id, "skill_id")?);
        ensure_non_zero(skill_id.as_u128(), "skill_id")?;
        let revision = SkillRevision::new(descriptor.revision)
            .map_err(|_| AgentProtocolError::InvalidRevision(SkillRevisionError::Zero))?;
        if skills
            .last()
            .is_some_and(|previous: &SkillDescriptor| previous.skill_id() >= skill_id)
        {
            return Err(AgentProtocolError::InvalidArgument(
                "skill order or duplicate",
            ));
        }
        if descriptor.required_capability_ids.len() > crate::MAX_CAPABILITY_MANIFEST_REQUIREMENTS {
            return Err(AgentProtocolError::InvalidArgument("requirement count"));
        }
        let mut requirements = Vec::with_capacity(descriptor.required_capability_ids.len());
        for bytes in descriptor.required_capability_ids {
            let capability_id = CapabilityId::from_u128(parse_id(&bytes, "capability_id")?);
            ensure_non_zero(capability_id.as_u128(), "capability_id")?;
            if !capabilities
                .iter()
                .any(|capability| capability.capability_id() == capability_id)
            {
                return Err(AgentProtocolError::InvalidArgument(
                    "unknown capability requirement",
                ));
            }
            requirements.push(capability_id);
        }
        let skill = SkillDescriptor::new(
            skill_id,
            revision,
            &requirements,
            requirement_limit,
            if descriptor.cancellation_supported {
                CancellationSupport::Supported
            } else {
                CancellationSupport::Unsupported
            },
        )
        .map_err(|_| AgentProtocolError::InvalidArgument("skill descriptor"))?;
        arguments.push(decode_skill_arguments(descriptor.argument_profile)?);
        skills.push(skill);
    }

    let mut digest = [0_u8; 32];
    digest.copy_from_slice(&value.capability_digest);
    Ok((
        session_id,
        AgentCapabilitySnapshot {
            capabilities: capabilities.into_boxed_slice(),
            digest: CapabilityDigest::from_bytes(digest),
            skills: skills.into_boxed_slice(),
            arguments: arguments.into_boxed_slice(),
        },
    ))
}

/// Session-bound request for the semantic capability snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AgentCapabilityRequest {
    session_id: SessionId,
}

impl AgentCapabilityRequest {
    /// Creates a capability request for a non-zero session.
    ///
    /// # Errors
    ///
    /// Returns [`AgentProtocolError::ZeroSession`] for the reserved zero ID.
    pub fn new(session_id: SessionId) -> Result<Self, AgentProtocolError> {
        if session_id.as_u128() == 0 {
            return Err(AgentProtocolError::ZeroSession);
        }
        Ok(Self { session_id })
    }

    /// Returns the session requesting the snapshot.
    #[must_use]
    pub const fn session_id(self) -> SessionId {
        self.session_id
    }
}

/// Session-opening request supplied by an authenticated Agent adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentSessionOpen {
    client_nonce: Box<[u8]>,
    principal_id: PrincipalId,
    requested_at: Timestamp,
    valid_until: Timestamp,
}

impl AgentSessionOpen {
    /// Validates a bounded session-opening request.
    ///
    /// # Errors
    ///
    /// Returns [`AgentProtocolError`] for a zero principal, invalid nonce, or
    /// invalid time window.
    pub fn new(
        principal_id: PrincipalId,
        client_nonce: &[u8],
        requested_at: Timestamp,
        valid_until: Timestamp,
    ) -> Result<Self, AgentProtocolError> {
        ensure_non_zero(principal_id.as_u128(), "principal_id")?;
        if !(MIN_AGENT_NONCE_BYTES..=MAX_AGENT_NONCE_BYTES).contains(&client_nonce.len()) {
            return Err(AgentProtocolError::NonceLength(client_nonce.len()));
        }
        ensure_non_empty_window(requested_at, valid_until)?;
        Ok(Self {
            client_nonce: client_nonce.to_vec().into_boxed_slice(),
            principal_id,
            requested_at,
            valid_until,
        })
    }

    /// Returns the principal requesting the session.
    #[must_use]
    pub const fn principal_id(&self) -> PrincipalId {
        self.principal_id
    }

    /// Returns the opaque client nonce.
    #[must_use]
    pub fn client_nonce(&self) -> &[u8] {
        &self.client_nonce
    }

    /// Returns the request timestamp.
    #[must_use]
    pub const fn requested_at(&self) -> Timestamp {
        self.requested_at
    }

    /// Returns the requested exclusive lease deadline.
    #[must_use]
    pub const fn valid_until(&self) -> Timestamp {
        self.valid_until
    }
}

/// Accepted Agent session and its worker capability trust anchor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AgentSessionAccepted {
    accepted_at: Timestamp,
    capability_digest: CapabilityDigest,
    session_id: SessionId,
    valid_until: Timestamp,
}

/// Bounded reason for rejecting a public Agent session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AgentRejectionCode {
    /// The request was malformed or otherwise invalid.
    Invalid,
    /// The runtime cannot admit another session or invocation.
    Busy,
    /// The requested lease window has expired.
    Expired,
    /// The authenticated principal is not authorized.
    Unauthorized,
}

/// Session-opening rejection that never reaches the actuator path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AgentSessionRejected {
    code: AgentRejectionCode,
}

impl AgentSessionRejected {
    /// Creates a typed rejection with a non-unspecified reason.
    #[must_use]
    pub const fn new(code: AgentRejectionCode) -> Self {
        Self { code }
    }

    /// Returns the rejection reason.
    #[must_use]
    pub const fn code(self) -> AgentRejectionCode {
        self.code
    }
}

impl AgentSessionAccepted {
    /// Validates a session acceptance response.
    ///
    /// # Errors
    ///
    /// Returns [`AgentProtocolError`] for zero identity, invalid time, or an
    /// incorrectly sized capability digest.
    pub fn new(
        session_id: SessionId,
        accepted_at: Timestamp,
        valid_until: Timestamp,
        capability_digest: CapabilityDigest,
    ) -> Result<Self, AgentProtocolError> {
        if session_id.as_u128() == 0 {
            return Err(AgentProtocolError::ZeroSession);
        }
        ensure_non_empty_window(accepted_at, valid_until)?;
        Ok(Self {
            accepted_at,
            capability_digest,
            session_id,
            valid_until,
        })
    }

    /// Returns the accepted session identity.
    #[must_use]
    pub const fn session_id(self) -> SessionId {
        self.session_id
    }

    /// Returns the acceptance timestamp.
    #[must_use]
    pub const fn accepted_at(self) -> Timestamp {
        self.accepted_at
    }

    /// Returns the exclusive session deadline.
    #[must_use]
    pub const fn valid_until(self) -> Timestamp {
        self.valid_until
    }

    /// Returns the capability trust-anchor digest.
    #[must_use]
    pub const fn capability_digest(self) -> CapabilityDigest {
        self.capability_digest
    }
}

/// Session heartbeat that can only renew the authenticated session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AgentSessionHeartbeat {
    received_at: Timestamp,
    session_id: SessionId,
    valid_until: Timestamp,
}

impl AgentSessionHeartbeat {
    /// Validates a heartbeat and its proposed exclusive deadline.
    ///
    /// # Errors
    ///
    /// Returns [`AgentProtocolError`] for a zero session or invalid time.
    pub fn new(
        session_id: SessionId,
        received_at: Timestamp,
        valid_until: Timestamp,
    ) -> Result<Self, AgentProtocolError> {
        if session_id.as_u128() == 0 {
            return Err(AgentProtocolError::ZeroSession);
        }
        ensure_non_empty_window(received_at, valid_until)?;
        Ok(Self {
            received_at,
            session_id,
            valid_until,
        })
    }

    /// Returns the session identity.
    #[must_use]
    pub const fn session_id(self) -> SessionId {
        self.session_id
    }

    /// Returns when the heartbeat was received.
    #[must_use]
    pub const fn received_at(self) -> Timestamp {
        self.received_at
    }

    /// Returns the proposed exclusive deadline.
    #[must_use]
    pub const fn valid_until(self) -> Timestamp {
        self.valid_until
    }
}

/// Encodes a validated session-opening request.
#[must_use]
pub fn encode_agent_session_open(value: &AgentSessionOpen) -> agent_wire::OpenSession {
    agent_wire::OpenSession {
        principal_id: id(value.principal_id().as_u128()),
        client_nonce: value.client_nonce().to_vec(),
        requested_at: Some(encode_timestamp(value.requested_at())),
        valid_until: Some(encode_timestamp(value.valid_until())),
    }
}

/// Decodes and validates a session-opening request.
///
/// # Errors
///
/// Returns [`AgentProtocolError`] when a required field, identifier, nonce, or
/// timestamp is malformed.
pub fn decode_agent_session_open(
    value: agent_wire::OpenSession,
) -> Result<AgentSessionOpen, AgentProtocolError> {
    AgentSessionOpen::new(
        PrincipalId::from_u128(parse_id(&value.principal_id, "principal_id")?),
        &value.client_nonce,
        decode_timestamp(&required(value.requested_at, "requested_at")?)?,
        decode_timestamp(&required(value.valid_until, "valid_until")?)?,
    )
}

/// Encodes a validated session acceptance.
#[must_use]
pub fn encode_agent_session_accepted(value: AgentSessionAccepted) -> agent_wire::SessionAccepted {
    agent_wire::SessionAccepted {
        session_id: id(value.session_id().as_u128()),
        accepted_at: Some(encode_timestamp(value.accepted_at())),
        valid_until: Some(encode_timestamp(value.valid_until())),
        capability_digest: value.capability_digest().into_bytes().to_vec(),
    }
}

/// Encodes a typed session rejection.
#[must_use]
pub fn encode_agent_session_rejected(value: AgentSessionRejected) -> agent_wire::SessionRejected {
    agent_wire::SessionRejected {
        code: encode_rejection_code(value.code()) as i32,
    }
}

/// Decodes and validates a typed session rejection.
///
/// # Errors
///
/// Returns [`AgentProtocolError::InvalidArgument`] for the unspecified enum
/// value; it is never a valid public rejection reason.
pub fn decode_agent_session_rejected(
    value: agent_wire::SessionRejected,
) -> Result<AgentSessionRejected, AgentProtocolError> {
    Ok(AgentSessionRejected::new(decode_rejection_code(
        value.code,
    )?))
}

/// Decodes and validates a session acceptance.
///
/// # Errors
///
/// Returns [`AgentProtocolError`] when a required field, identifier, digest, or
/// timestamp is malformed.
pub fn decode_agent_session_accepted(
    value: agent_wire::SessionAccepted,
) -> Result<AgentSessionAccepted, AgentProtocolError> {
    if value.capability_digest.len() != 32 {
        return Err(AgentProtocolError::DigestLength(
            value.capability_digest.len(),
        ));
    }
    let mut digest = [0_u8; 32];
    digest.copy_from_slice(&value.capability_digest);
    AgentSessionAccepted::new(
        SessionId::from_u128(parse_id(&value.session_id, "session_id")?),
        decode_timestamp(&required(value.accepted_at, "accepted_at")?)?,
        decode_timestamp(&required(value.valid_until, "valid_until")?)?,
        CapabilityDigest::from_bytes(digest),
    )
}

/// Encodes a validated session heartbeat.
#[must_use]
pub fn encode_agent_session_heartbeat(
    value: AgentSessionHeartbeat,
) -> agent_wire::SessionHeartbeat {
    agent_wire::SessionHeartbeat {
        session_id: id(value.session_id().as_u128()),
        received_at: Some(encode_timestamp(value.received_at())),
        valid_until: Some(encode_timestamp(value.valid_until())),
    }
}

/// Decodes and validates a session heartbeat.
///
/// # Errors
///
/// Returns [`AgentProtocolError`] when a required field, identifier, or
/// timestamp is malformed.
pub fn decode_agent_session_heartbeat(
    value: agent_wire::SessionHeartbeat,
) -> Result<AgentSessionHeartbeat, AgentProtocolError> {
    AgentSessionHeartbeat::new(
        SessionId::from_u128(parse_id(&value.session_id, "session_id")?),
        decode_timestamp(&required(value.received_at, "received_at")?)?,
        decode_timestamp(&required(value.valid_until, "valid_until")?)?,
    )
}

/// Encodes a session-bound capability request.
#[must_use]
pub fn encode_agent_capability_request(
    value: AgentCapabilityRequest,
) -> agent_wire::CapabilityRequest {
    agent_wire::CapabilityRequest {
        session_id: id(value.session_id().as_u128()),
    }
}

/// Decodes and validates a session-bound capability request.
///
/// # Errors
///
/// Returns [`AgentProtocolError`] when the session identity is malformed.
pub fn decode_agent_capability_request(
    value: &agent_wire::CapabilityRequest,
) -> Result<AgentCapabilityRequest, AgentProtocolError> {
    AgentCapabilityRequest::new(SessionId::from_u128(parse_id(
        &value.session_id,
        "session_id",
    )?))
}

/// Encodes a validated typed Agent invocation.
#[must_use]
pub fn encode_agent_invocation(value: AgentInvocationRequest) -> agent_wire::InvokeSkill {
    let arguments = match value.arguments() {
        AgentInvocationArguments::MotionMoveTo(pose) => {
            agent_wire::invoke_skill::Arguments::MotionMoveTo(agent_wire::MotionMoveTo {
                frame_id: id(pose.frame().as_u128()),
                x_meters: pose.x_meters(),
                y_meters: pose.y_meters(),
                heading_radians: pose.heading_radians(),
            })
        }
        AgentInvocationArguments::WorldMoveTo(selection) => {
            agent_wire::invoke_skill::Arguments::WorldMoveTo(encode_world_move_to(selection))
        }
        AgentInvocationArguments::Gripper(intent) => {
            let (operation, scalar) = encode_gripper_intent(intent);
            agent_wire::invoke_skill::Arguments::Gripper(agent_wire::GripperCommand {
                operation: operation as i32,
                value: scalar,
            })
        }
    };
    agent_wire::InvokeSkill {
        session_id: id(value.session_id().as_u128()),
        invocation_id: id(value.invocation_id().as_u128()),
        correlation_id: id(value.correlation_id().as_u128()),
        skill_id: id(value.skill_id().as_u128()),
        revision: value.revision().get(),
        requested_at: Some(encode_timestamp(value.requested_at())),
        deadline: Some(encode_timestamp(value.deadline())),
        arguments: Some(arguments),
    }
}

/// Decodes and validates a typed Agent invocation.
///
/// # Errors
///
/// Returns [`AgentProtocolError`] when an identity, revision, timestamp,
/// oneof, pose, or gripper argument is malformed.
pub fn decode_agent_invocation(
    value: agent_wire::InvokeSkill,
) -> Result<AgentInvocationRequest, AgentProtocolError> {
    let arguments = match value
        .arguments
        .ok_or(AgentProtocolError::MissingField("arguments"))?
    {
        agent_wire::invoke_skill::Arguments::MotionMoveTo(pose) => {
            AgentInvocationArguments::MotionMoveTo(
                PlanarPose::new(
                    FrameId::from_u128(parse_id(&pose.frame_id, "frame_id")?),
                    pose.x_meters,
                    pose.y_meters,
                    pose.heading_radians,
                )
                .map_err(AgentProtocolError::InvalidPose)?,
            )
        }
        agent_wire::invoke_skill::Arguments::WorldMoveTo(selection) => {
            AgentInvocationArguments::WorldMoveTo(decode_world_move_to(selection)?)
        }
        agent_wire::invoke_skill::Arguments::Gripper(command) => {
            AgentInvocationArguments::Gripper(decode_gripper_intent(command)?)
        }
    };
    AgentInvocationRequest::new(
        SessionId::from_u128(parse_id(&value.session_id, "session_id")?),
        InvocationId::from_u128(parse_id(&value.invocation_id, "invocation_id")?),
        CorrelationId::new(parse_id(&value.correlation_id, "correlation_id")?)
            .ok_or(AgentProtocolError::ZeroIdentifier("correlation_id"))?,
        SkillId::from_u128(parse_id(&value.skill_id, "skill_id")?),
        SkillRevision::new(value.revision).map_err(AgentProtocolError::InvalidRevision)?,
        decode_timestamp(&required(value.requested_at, "requested_at")?)?,
        decode_timestamp(&required(value.deadline, "deadline")?)?,
        arguments,
    )
}

fn encode_world_move_to(selection: WorldEntitySelection) -> agent_wire::WorldMoveTo {
    let record = selection.record();
    // AgentInvocationRequest construction proves point + landmark. No target
    // is provided separately and no validity/source/version is refreshed here.
    let pose = record.geometry().pose();
    agent_wire::WorldMoveTo {
        scene_revision: selection.scene_revision().get(),
        entity: Some(agent_wire::WorldEntity {
            entity_id: id(record.entity_id().as_u128()),
            class: agent_wire::WorldEntityClass::Landmark as i32,
            confidence: record.confidence().get(),
            version: record.version().get(),
            source_id: id(record.source().as_u128()),
            observed_at: Some(encode_timestamp(record.observed_at())),
            valid_until: Some(encode_timestamp(record.valid_until())),
            geometry: Some(agent_wire::world_entity::Geometry::Point(
                agent_wire::PlanarPose {
                    frame_id: id(pose.frame().as_u128()),
                    x_meters: pose.x_meters(),
                    y_meters: pose.y_meters(),
                    heading_radians: pose.heading_radians(),
                },
            )),
        }),
    }
}

fn decode_world_move_to(
    value: agent_wire::WorldMoveTo,
) -> Result<WorldEntitySelection, AgentProtocolError> {
    let entity = required(value.entity, "world_move_to.entity")?;
    if entity.class != agent_wire::WorldEntityClass::Landmark as i32 {
        return Err(AgentProtocolError::InvalidArgument(
            "World motion requires landmark class",
        ));
    }
    let agent_wire::world_entity::Geometry::Point(point) =
        required(entity.geometry, "world_move_to.geometry")?
    else {
        return Err(AgentProtocolError::InvalidArgument(
            "World motion requires point geometry",
        ));
    };
    let frame = parse_id(&point.frame_id, "world_move_to.frame_id")?;
    ensure_non_zero(frame, "world_move_to.frame_id")?;
    let entity_id = parse_id(&entity.entity_id, "world_move_to.entity_id")?;
    ensure_non_zero(entity_id, "world_move_to.entity_id")?;
    let source = parse_id(&entity.source_id, "world_move_to.source_id")?;
    ensure_non_zero(source, "world_move_to.source_id")?;
    let pose = PlanarPose::new(
        FrameId::from_u128(frame),
        point.x_meters,
        point.y_meters,
        point.heading_radians,
    )
    .map_err(AgentProtocolError::InvalidPose)?;
    let record = WorldEntityRecord::new(
        WorldEntityId::from_u128(entity_id),
        WorldEntityClass::Landmark,
        WorldEntityGeometry::point(pose),
        WorldEntityConfidence::new(entity.confidence)
            .map_err(AgentProtocolError::InvalidWorldEntity)?,
        StateVersion::new(entity.version),
        StateSourceId::from_u128(source),
        decode_timestamp(&required(entity.observed_at, "world_move_to.observed_at")?)?,
        decode_timestamp(&required(entity.valid_until, "world_move_to.valid_until")?)?,
    )
    .map_err(AgentProtocolError::InvalidWorldEntity)?;
    Ok(WorldEntitySelection::new(
        record,
        WorldSceneRevision::new(value.scene_revision),
    ))
}

/// Encodes an accepted invocation envelope.
#[must_use]
pub fn encode_agent_invocation_accepted(
    value: AgentInvocationAccepted,
) -> agent_wire::InvocationAccepted {
    agent_wire::InvocationAccepted {
        session_id: id(value.session_id().as_u128()),
        invocation_id: id(value.invocation_id().as_u128()),
        execution_id: id(value.execution_id().as_u128()),
        accepted_at: Some(encode_timestamp(value.accepted_at())),
    }
}

/// Decodes an accepted invocation envelope.
///
/// # Errors
///
/// Returns [`AgentProtocolError`] when an identity or timestamp is malformed.
pub fn decode_agent_invocation_accepted(
    value: agent_wire::InvocationAccepted,
) -> Result<AgentInvocationAccepted, AgentProtocolError> {
    AgentInvocationAccepted::new(
        SessionId::from_u128(parse_id(&value.session_id, "session_id")?),
        InvocationId::from_u128(parse_id(&value.invocation_id, "invocation_id")?),
        ExecutionId::from_u128(parse_id(&value.execution_id, "execution_id")?),
        decode_timestamp(&required(value.accepted_at, "accepted_at")?)?,
    )
}

/// Encodes a typed invocation admission rejection.
#[must_use]
pub fn encode_agent_invocation_rejected(
    value: AgentInvocationRejected,
) -> agent_wire::InvocationRejected {
    agent_wire::InvocationRejected {
        session_id: id(value.session_id().as_u128()),
        invocation_id: id(value.invocation_id().as_u128()),
        code: encode_rejection_code(value.code()) as i32,
        rejected_at: Some(encode_timestamp(value.rejected_at())),
    }
}

/// Decodes a typed invocation admission rejection.
///
/// # Errors
///
/// Returns [`AgentProtocolError`] when an identity, rejection code, or
/// timestamp is malformed.
pub fn decode_agent_invocation_rejected(
    value: agent_wire::InvocationRejected,
) -> Result<AgentInvocationRejected, AgentProtocolError> {
    AgentInvocationRejected::new(
        SessionId::from_u128(parse_id(&value.session_id, "session_id")?),
        InvocationId::from_u128(parse_id(&value.invocation_id, "invocation_id")?),
        decode_rejection_code(value.code)?,
        decode_timestamp(&required(value.rejected_at, "rejected_at")?)?,
    )
}

/// Encodes a bounded public progress projection.
#[must_use]
pub fn encode_agent_invocation_progress(
    value: AgentInvocationProgress,
) -> agent_wire::InvocationProgress {
    agent_wire::InvocationProgress {
        session_id: id(value.session_id().as_u128()),
        invocation_id: id(value.invocation_id().as_u128()),
        execution_id: id(value.execution_id().as_u128()),
        version: value.version().get(),
        observed_at: Some(encode_timestamp(value.observed_at())),
        phase: encode_agent_phase(value.phase()) as i32,
    }
}

/// Decodes a bounded public progress projection.
///
/// # Errors
///
/// Returns [`AgentProtocolError`] when an identity, timestamp, version, or
/// phase is malformed.
pub fn decode_agent_invocation_progress(
    value: agent_wire::InvocationProgress,
) -> Result<AgentInvocationProgress, AgentProtocolError> {
    AgentInvocationProgress::new(
        SessionId::from_u128(parse_id(&value.session_id, "session_id")?),
        InvocationId::from_u128(parse_id(&value.invocation_id, "invocation_id")?),
        ExecutionId::from_u128(parse_id(&value.execution_id, "execution_id")?),
        SkillProgressVersion::from_u64(value.version),
        decode_timestamp(&required(value.observed_at, "observed_at")?)?,
        decode_agent_phase(value.phase)?,
    )
}

/// Encodes a terminal receipt projection without its internal child ledger.
#[must_use]
pub fn encode_agent_invocation_receipt(
    value: AgentInvocationReceipt,
) -> agent_wire::InvocationReceipt {
    agent_wire::InvocationReceipt {
        session_id: id(value.session_id().as_u128()),
        invocation_id: id(value.invocation_id().as_u128()),
        execution_id: id(value.execution_id().as_u128()),
        outcome: encode_agent_outcome(value.outcome()) as i32,
        terminal_at: Some(encode_timestamp(value.terminal_at())),
        completed_primary_steps: value.completed_primary_steps(),
    }
}

/// Decodes a terminal receipt projection.
///
/// # Errors
///
/// Returns [`AgentProtocolError`] when an identity, timestamp, or outcome is
/// malformed.
pub fn decode_agent_invocation_receipt(
    value: agent_wire::InvocationReceipt,
) -> Result<AgentInvocationReceipt, AgentProtocolError> {
    AgentInvocationReceipt::new(
        SessionId::from_u128(parse_id(&value.session_id, "session_id")?),
        InvocationId::from_u128(parse_id(&value.invocation_id, "invocation_id")?),
        ExecutionId::from_u128(parse_id(&value.execution_id, "execution_id")?),
        decode_agent_outcome(value.outcome)?,
        decode_timestamp(&required(value.terminal_at, "terminal_at")?)?,
        value.completed_primary_steps,
    )
}

/// Encodes an Agent-safe capability snapshot without device identities.
#[must_use]
pub fn encode_agent_capability_snapshot(
    session_id: SessionId,
    snapshot: &AgentCapabilitySnapshot,
) -> agent_wire::CapabilitySnapshot {
    agent_wire::CapabilitySnapshot {
        session_id: id(session_id.as_u128()),
        capability_digest: snapshot.digest().into_bytes().to_vec(),
        capabilities: snapshot
            .capabilities()
            .iter()
            .copied()
            .map(|descriptor| agent_wire::CapabilityDescriptor {
                capability_id: id(descriptor.capability_id().as_u128()),
                required_lifecycle: encode_lifecycle(descriptor.required_lifecycle()) as i32,
                required_mode: encode_mode(descriptor.required_mode()) as i32,
                requires_configuration: descriptor.requires_configuration(),
            })
            .collect(),
        skills: snapshot
            .skills()
            .iter()
            .map(|descriptor| agent_wire::SkillDescriptor {
                skill_id: id(descriptor.skill_id().as_u128()),
                revision: descriptor.revision().get(),
                required_capability_ids: descriptor
                    .required_capabilities()
                    .iter()
                    .map(|id_value| id(id_value.as_u128()))
                    .collect(),
                cancellation_supported: descriptor.cancellation_support()
                    == CancellationSupport::Supported,
                argument_profile: snapshot
                    .arguments_for(descriptor.skill_id())
                    .map(encode_skill_arguments),
            })
            .collect(),
    }
}

fn encode_skill_arguments(
    value: AgentSkillArguments,
) -> agent_wire::skill_descriptor::ArgumentProfile {
    use agent_wire::skill_descriptor::ArgumentProfile;
    match value {
        AgentSkillArguments::MotionMoveTo => {
            ArgumentProfile::MotionMoveTo(agent_wire::MotionMoveToProfile {})
        }
        AgentSkillArguments::GripperCommand => {
            ArgumentProfile::Gripper(agent_wire::GripperCommandProfile {})
        }
        AgentSkillArguments::WorldMoveTo(profile) => {
            ArgumentProfile::WorldMoveTo(agent_wire::WorldMotionProfile {
                control_frame_id: id(profile.control_frame().as_u128()),
                minimum_confidence: profile.minimum_confidence().get(),
            })
        }
    }
}

fn decode_skill_arguments(
    value: Option<agent_wire::skill_descriptor::ArgumentProfile>,
) -> Result<Option<AgentSkillArguments>, AgentProtocolError> {
    use agent_wire::skill_descriptor::ArgumentProfile;
    value
        .map(|value| match value {
            ArgumentProfile::MotionMoveTo(_) => Ok(AgentSkillArguments::MotionMoveTo),
            ArgumentProfile::Gripper(_) => Ok(AgentSkillArguments::GripperCommand),
            ArgumentProfile::WorldMoveTo(profile) => {
                let frame =
                    FrameId::from_u128(parse_id(&profile.control_frame_id, "control_frame_id")?);
                let confidence = WorldEntityConfidence::new(profile.minimum_confidence)
                    .map_err(AgentProtocolError::InvalidWorldEntity)?;
                AgentWorldMotionProfile::new(frame, confidence)
                    .map(AgentSkillArguments::WorldMoveTo)
            }
        })
        .transpose()
}

/// Invalid public Agent edge metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentProtocolError {
    /// Client nonce length is outside the compiled bound.
    NonceLength(usize),
    /// A required identifier has the wrong byte length.
    IdentifierLength {
        /// Field whose identifier was malformed.
        field: &'static str,
        /// Received byte length.
        actual: usize,
    },
    /// A required timestamp or nested message is absent.
    MissingField(&'static str),
    /// Timestamp clock identity or enum is invalid.
    InvalidTimestamp(&'static str),
    /// A timestamp window is empty, reversed, or uses another clock.
    InvalidTime(TimeError),
    /// Session identity is the reserved zero value.
    ZeroSession,
    /// A non-session identity is the reserved zero value.
    ZeroIdentifier(&'static str),
    /// Capability digest is not exactly 32 bytes.
    DigestLength(usize),
    /// Skill revision is zero and therefore cannot select executable semantics.
    InvalidRevision(SkillRevisionError),
    /// A planar pose failed its finite/range validation.
    InvalidPose(MotionValueError),
    /// A gripper scalar failed its finite/non-negative validation.
    InvalidGripper(GripperValueError),
    /// Complete World entity geometry, confidence or provenance is incoherent.
    InvalidWorldEntity(WorldEntityValueError),
    /// World navigation accepts only a point landmark.
    InvalidWorldMotion(WorldMotionIntentError),
    /// A wire enum or argument combination is not part of the schema contract.
    InvalidArgument(&'static str),
    /// The fixed frame correlation differs from the request-body correlation.
    CorrelationMismatch {
        /// Correlation carried by the fixed frame header.
        expected: CorrelationId,
        /// Correlation carried by the typed request body.
        actual: CorrelationId,
    },
}

impl fmt::Display for AgentProtocolError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "invalid Agent edge protocol metadata: {self:?}")
    }
}

impl Error for AgentProtocolError {}

fn ensure_non_empty_window(start: Timestamp, end: Timestamp) -> Result<(), AgentProtocolError> {
    end.checked_duration_since(start)
        .map_err(AgentProtocolError::InvalidTime)?;
    if start.as_nanos() >= end.as_nanos() {
        return Err(AgentProtocolError::InvalidTimestamp("empty time window"));
    }
    Ok(())
}

fn ensure_non_zero(value: u128, field: &'static str) -> Result<(), AgentProtocolError> {
    if value == 0 {
        Err(AgentProtocolError::ZeroIdentifier(field))
    } else {
        Ok(())
    }
}

fn id(value: u128) -> Vec<u8> {
    value.to_be_bytes().to_vec()
}

fn parse_id(bytes: &[u8], field: &'static str) -> Result<u128, AgentProtocolError> {
    let value: [u8; 16] = bytes
        .try_into()
        .map_err(|_| AgentProtocolError::IdentifierLength {
            field,
            actual: bytes.len(),
        })?;
    Ok(u128::from_be_bytes(value))
}

fn required<T>(value: Option<T>, field: &'static str) -> Result<T, AgentProtocolError> {
    value.ok_or(AgentProtocolError::MissingField(field))
}

fn encode_timestamp(value: Timestamp) -> agent_wire::Timestamp {
    agent_wire::Timestamp {
        kind: encode_clock_kind(value.domain().kind()) as i32,
        clock_id: id(value.domain().id().get()),
        nanos: value.as_nanos(),
    }
}

fn decode_timestamp(value: &agent_wire::Timestamp) -> Result<Timestamp, AgentProtocolError> {
    let clock_id = ClockId::new(parse_id(&value.clock_id, "clock_id")?)
        .ok_or(AgentProtocolError::InvalidTimestamp("zero clock_id"))?;
    let kind = decode_clock_kind(value.kind)?;
    Ok(Timestamp::from_nanos(
        ClockDomain::new(kind, clock_id),
        value.nanos,
    ))
}

fn encode_gripper_intent(intent: GripperIntent) -> (agent_wire::GripperOperation, f64) {
    match intent {
        GripperIntent::Open => (agent_wire::GripperOperation::Open, 0.0),
        GripperIntent::CloseToWidth { width } => (
            agent_wire::GripperOperation::CloseToWidth,
            width.millimetres(),
        ),
        GripperIntent::Hold { force } => (agent_wire::GripperOperation::Hold, force.newtons()),
    }
}

fn decode_gripper_intent(
    command: agent_wire::GripperCommand,
) -> Result<GripperIntent, AgentProtocolError> {
    let operation = agent_wire::GripperOperation::try_from(command.operation)
        .map_err(|_| AgentProtocolError::InvalidArgument("gripper operation"))?;
    match operation {
        agent_wire::GripperOperation::Open if command.value == 0.0 => Ok(GripperIntent::Open),
        agent_wire::GripperOperation::CloseToWidth => Ok(GripperIntent::CloseToWidth {
            width: GripperWidth::new(command.value).map_err(AgentProtocolError::InvalidGripper)?,
        }),
        agent_wire::GripperOperation::Hold => Ok(GripperIntent::Hold {
            force: GripperForce::new(command.value).map_err(AgentProtocolError::InvalidGripper)?,
        }),
        agent_wire::GripperOperation::Open => Err(AgentProtocolError::InvalidArgument(
            "open value must be zero",
        )),
        agent_wire::GripperOperation::Unspecified => {
            Err(AgentProtocolError::InvalidArgument("gripper operation"))
        }
    }
}

const fn encode_rejection_code(value: AgentRejectionCode) -> agent_wire::RejectionCode {
    match value {
        AgentRejectionCode::Invalid => agent_wire::RejectionCode::Invalid,
        AgentRejectionCode::Busy => agent_wire::RejectionCode::Busy,
        AgentRejectionCode::Expired => agent_wire::RejectionCode::Expired,
        AgentRejectionCode::Unauthorized => agent_wire::RejectionCode::Unauthorized,
    }
}

fn decode_rejection_code(value: i32) -> Result<AgentRejectionCode, AgentProtocolError> {
    match agent_wire::RejectionCode::try_from(value)
        .map_err(|_| AgentProtocolError::InvalidArgument("rejection code"))?
    {
        agent_wire::RejectionCode::Invalid => Ok(AgentRejectionCode::Invalid),
        agent_wire::RejectionCode::Busy => Ok(AgentRejectionCode::Busy),
        agent_wire::RejectionCode::Expired => Ok(AgentRejectionCode::Expired),
        agent_wire::RejectionCode::Unauthorized => Ok(AgentRejectionCode::Unauthorized),
        agent_wire::RejectionCode::Unspecified => {
            Err(AgentProtocolError::InvalidArgument("rejection code"))
        }
    }
}

fn encode_agent_phase(value: AgentInvocationPhase) -> agent_wire::InvocationPhase {
    match value {
        AgentInvocationPhase::Ready => agent_wire::InvocationPhase::Ready,
        AgentInvocationPhase::Executing => agent_wire::InvocationPhase::Executing,
        AgentInvocationPhase::RecoveryPending => agent_wire::InvocationPhase::RecoveryPending,
        AgentInvocationPhase::Recovering => agent_wire::InvocationPhase::Recovering,
        AgentInvocationPhase::Cancelling => agent_wire::InvocationPhase::Cancelling,
        AgentInvocationPhase::Succeeded => agent_wire::InvocationPhase::Succeeded,
        AgentInvocationPhase::Failed => agent_wire::InvocationPhase::Failed,
        AgentInvocationPhase::FailedRecovered => agent_wire::InvocationPhase::FailedRecovered,
        AgentInvocationPhase::RecoveryFailed => agent_wire::InvocationPhase::RecoveryFailed,
        AgentInvocationPhase::Cancelled => agent_wire::InvocationPhase::Cancelled,
        AgentInvocationPhase::LeaseExpired => agent_wire::InvocationPhase::LeaseExpired,
        AgentInvocationPhase::DeadlineReached => agent_wire::InvocationPhase::DeadlineReached,
        AgentInvocationPhase::NeedsIntervention => agent_wire::InvocationPhase::NeedsIntervention,
    }
}

fn decode_agent_phase(value: i32) -> Result<AgentInvocationPhase, AgentProtocolError> {
    match agent_wire::InvocationPhase::try_from(value)
        .map_err(|_| AgentProtocolError::InvalidArgument("invocation phase"))?
    {
        agent_wire::InvocationPhase::Ready => Ok(AgentInvocationPhase::Ready),
        agent_wire::InvocationPhase::Executing => Ok(AgentInvocationPhase::Executing),
        agent_wire::InvocationPhase::RecoveryPending => Ok(AgentInvocationPhase::RecoveryPending),
        agent_wire::InvocationPhase::Recovering => Ok(AgentInvocationPhase::Recovering),
        agent_wire::InvocationPhase::Cancelling => Ok(AgentInvocationPhase::Cancelling),
        agent_wire::InvocationPhase::Succeeded => Ok(AgentInvocationPhase::Succeeded),
        agent_wire::InvocationPhase::Failed => Ok(AgentInvocationPhase::Failed),
        agent_wire::InvocationPhase::FailedRecovered => Ok(AgentInvocationPhase::FailedRecovered),
        agent_wire::InvocationPhase::RecoveryFailed => Ok(AgentInvocationPhase::RecoveryFailed),
        agent_wire::InvocationPhase::Cancelled => Ok(AgentInvocationPhase::Cancelled),
        agent_wire::InvocationPhase::LeaseExpired => Ok(AgentInvocationPhase::LeaseExpired),
        agent_wire::InvocationPhase::DeadlineReached => Ok(AgentInvocationPhase::DeadlineReached),
        agent_wire::InvocationPhase::NeedsIntervention => {
            Ok(AgentInvocationPhase::NeedsIntervention)
        }
        agent_wire::InvocationPhase::Unspecified => {
            Err(AgentProtocolError::InvalidArgument("invocation phase"))
        }
    }
}

fn encode_agent_outcome(value: SkillRunOutcome) -> agent_wire::InvocationOutcome {
    match value {
        SkillRunOutcome::Succeeded => agent_wire::InvocationOutcome::Succeeded,
        SkillRunOutcome::Failed => agent_wire::InvocationOutcome::Failed,
        SkillRunOutcome::FailedRecovered => agent_wire::InvocationOutcome::FailedRecovered,
        SkillRunOutcome::RecoveryFailed => agent_wire::InvocationOutcome::RecoveryFailed,
        SkillRunOutcome::Cancelled => agent_wire::InvocationOutcome::Cancelled,
        SkillRunOutcome::LeaseExpired => agent_wire::InvocationOutcome::LeaseExpired,
        SkillRunOutcome::DeadlineReached => agent_wire::InvocationOutcome::DeadlineReached,
        SkillRunOutcome::NeedsIntervention => agent_wire::InvocationOutcome::NeedsIntervention,
    }
}

fn decode_agent_outcome(value: i32) -> Result<SkillRunOutcome, AgentProtocolError> {
    match agent_wire::InvocationOutcome::try_from(value)
        .map_err(|_| AgentProtocolError::InvalidArgument("invocation outcome"))?
    {
        agent_wire::InvocationOutcome::Succeeded => Ok(SkillRunOutcome::Succeeded),
        agent_wire::InvocationOutcome::Failed => Ok(SkillRunOutcome::Failed),
        agent_wire::InvocationOutcome::FailedRecovered => Ok(SkillRunOutcome::FailedRecovered),
        agent_wire::InvocationOutcome::RecoveryFailed => Ok(SkillRunOutcome::RecoveryFailed),
        agent_wire::InvocationOutcome::Cancelled => Ok(SkillRunOutcome::Cancelled),
        agent_wire::InvocationOutcome::LeaseExpired => Ok(SkillRunOutcome::LeaseExpired),
        agent_wire::InvocationOutcome::DeadlineReached => Ok(SkillRunOutcome::DeadlineReached),
        agent_wire::InvocationOutcome::NeedsIntervention => Ok(SkillRunOutcome::NeedsIntervention),
        agent_wire::InvocationOutcome::Unspecified => {
            Err(AgentProtocolError::InvalidArgument("invocation outcome"))
        }
    }
}

fn encode_clock_kind(value: ClockKind) -> agent_wire::ClockKind {
    match value {
        ClockKind::Monotonic => agent_wire::ClockKind::Monotonic,
        ClockKind::Realtime => agent_wire::ClockKind::Realtime,
        ClockKind::Simulation => agent_wire::ClockKind::Simulation,
        ClockKind::External => agent_wire::ClockKind::External,
    }
}

fn decode_clock_kind(value: i32) -> Result<ClockKind, AgentProtocolError> {
    match agent_wire::ClockKind::try_from(value)
        .map_err(|_| AgentProtocolError::InvalidTimestamp("clock kind"))?
    {
        agent_wire::ClockKind::Monotonic => Ok(ClockKind::Monotonic),
        agent_wire::ClockKind::Realtime => Ok(ClockKind::Realtime),
        agent_wire::ClockKind::Simulation => Ok(ClockKind::Simulation),
        agent_wire::ClockKind::External => Ok(ClockKind::External),
        agent_wire::ClockKind::Unspecified => {
            Err(AgentProtocolError::InvalidTimestamp("clock kind"))
        }
    }
}

fn encode_lifecycle(value: LifecycleState) -> agent_wire::LifecycleState {
    match value {
        LifecycleState::Created => agent_wire::LifecycleState::Created,
        LifecycleState::Starting => agent_wire::LifecycleState::Starting,
        LifecycleState::Running => agent_wire::LifecycleState::Running,
        LifecycleState::Degraded => agent_wire::LifecycleState::Degraded,
        LifecycleState::Failed => agent_wire::LifecycleState::Failed,
        LifecycleState::Stopping => agent_wire::LifecycleState::Stopping,
        LifecycleState::Stopped => agent_wire::LifecycleState::Stopped,
    }
}

fn decode_lifecycle(value: i32) -> Result<LifecycleState, AgentProtocolError> {
    match agent_wire::LifecycleState::try_from(value)
        .map_err(|_| AgentProtocolError::InvalidArgument("lifecycle state"))?
    {
        agent_wire::LifecycleState::Created => Ok(LifecycleState::Created),
        agent_wire::LifecycleState::Starting => Ok(LifecycleState::Starting),
        agent_wire::LifecycleState::Running => Ok(LifecycleState::Running),
        agent_wire::LifecycleState::Degraded => Ok(LifecycleState::Degraded),
        agent_wire::LifecycleState::Failed => Ok(LifecycleState::Failed),
        agent_wire::LifecycleState::Stopping => Ok(LifecycleState::Stopping),
        agent_wire::LifecycleState::Stopped => Ok(LifecycleState::Stopped),
        agent_wire::LifecycleState::Unspecified => {
            Err(AgentProtocolError::InvalidArgument("lifecycle state"))
        }
    }
}

fn encode_mode(value: OperatingMode) -> agent_wire::OperatingMode {
    match value {
        OperatingMode::Manual => agent_wire::OperatingMode::Manual,
        OperatingMode::Assisted => agent_wire::OperatingMode::Assisted,
        OperatingMode::Autonomous => agent_wire::OperatingMode::Autonomous,
        OperatingMode::Maintenance => agent_wire::OperatingMode::Maintenance,
        OperatingMode::EmergencyStopped => agent_wire::OperatingMode::EmergencyStopped,
    }
}

fn decode_mode(value: i32) -> Result<OperatingMode, AgentProtocolError> {
    match agent_wire::OperatingMode::try_from(value)
        .map_err(|_| AgentProtocolError::InvalidArgument("operating mode"))?
    {
        agent_wire::OperatingMode::Manual => Ok(OperatingMode::Manual),
        agent_wire::OperatingMode::Assisted => Ok(OperatingMode::Assisted),
        agent_wire::OperatingMode::Autonomous => Ok(OperatingMode::Autonomous),
        agent_wire::OperatingMode::Maintenance => Ok(OperatingMode::Maintenance),
        agent_wire::OperatingMode::EmergencyStopped => Ok(OperatingMode::EmergencyStopped),
        agent_wire::OperatingMode::Unspecified => {
            Err(AgentProtocolError::InvalidArgument("operating mode"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MAX_CAPABILITY_MANIFEST_REQUIREMENTS;
    use kinetra_core::{SkillId, SkillRequirementLimit, SkillRevision};

    fn time(nanos: u64) -> Timestamp {
        Timestamp::from_nanos(ClockDomain::monotonic(7).expect("non-zero clock"), nanos)
    }

    #[test]
    fn agent_session_open_round_trips_with_strict_nonce_and_time() {
        let open = AgentSessionOpen::new(PrincipalId::from_u128(3), &[9; 16], time(10), time(20))
            .expect("valid open");
        let decoded =
            decode_agent_session_open(encode_agent_session_open(&open)).expect("round trip");
        assert_eq!(decoded, open);
    }

    #[test]
    fn agent_session_open_rejects_unbounded_nonce_and_reversed_window() {
        assert_eq!(
            AgentSessionOpen::new(PrincipalId::from_u128(0), &[9; 16], time(10), time(20)),
            Err(AgentProtocolError::ZeroIdentifier("principal_id"))
        );
        assert_eq!(
            AgentSessionOpen::new(PrincipalId::from_u128(3), &[9; 15], time(10), time(20)),
            Err(AgentProtocolError::NonceLength(15))
        );
        assert!(matches!(
            AgentSessionOpen::new(PrincipalId::from_u128(3), &[9; 16], time(20), time(10)),
            Err(AgentProtocolError::InvalidTime(
                TimeError::BeforeStart { .. }
            ))
        ));
    }

    #[test]
    fn agent_session_rejection_round_trips_and_unspecified_fails_closed() {
        let rejection = AgentSessionRejected::new(AgentRejectionCode::Unauthorized);
        assert_eq!(
            decode_agent_session_rejected(encode_agent_session_rejected(rejection))
                .expect("rejection round trip"),
            rejection
        );
        assert!(matches!(
            decode_agent_session_rejected(agent_wire::SessionRejected {
                code: agent_wire::RejectionCode::Unspecified as i32,
            }),
            Err(AgentProtocolError::InvalidArgument("rejection code"))
        ));
    }

    #[test]
    fn invocation_rejection_round_trips_and_rejects_unspecified_code() {
        let rejection = AgentInvocationRejected::new(
            SessionId::from_u128(4),
            InvocationId::from_u128(5),
            AgentRejectionCode::Busy,
            time(12),
        )
        .expect("valid invocation rejection");
        assert_eq!(
            decode_agent_invocation_rejected(encode_agent_invocation_rejected(rejection))
                .expect("rejection round trip"),
            rejection
        );
        assert!(matches!(
            decode_agent_invocation_rejected(agent_wire::InvocationRejected {
                session_id: 4_u128.to_be_bytes().to_vec(),
                invocation_id: 5_u128.to_be_bytes().to_vec(),
                code: agent_wire::RejectionCode::Unspecified as i32,
                rejected_at: Some(encode_timestamp(time(12))),
            }),
            Err(AgentProtocolError::InvalidArgument("rejection code"))
        ));
    }

    #[test]
    fn accepted_and_heartbeat_round_trip_and_reject_zero_session() {
        let accepted = AgentSessionAccepted::new(
            SessionId::from_u128(4),
            time(10),
            time(20),
            CapabilityDigest::from_bytes([8; 32]),
        )
        .expect("valid acceptance");
        assert_eq!(
            decode_agent_session_accepted(encode_agent_session_accepted(accepted))
                .expect("accepted round trip"),
            accepted
        );
        assert!(matches!(
            AgentSessionHeartbeat::new(SessionId::from_u128(0), time(10), time(20)),
            Err(AgentProtocolError::ZeroSession)
        ));
        let heartbeat = AgentSessionHeartbeat::new(SessionId::from_u128(4), time(10), time(30))
            .expect("valid heartbeat");
        assert_eq!(
            decode_agent_session_heartbeat(encode_agent_session_heartbeat(heartbeat))
                .expect("heartbeat round trip"),
            heartbeat
        );
    }

    #[test]
    fn typed_invocation_round_trips_motion_and_gripper_arguments() {
        let motion = AgentInvocationRequest::new(
            SessionId::from_u128(4),
            InvocationId::from_u128(5),
            CorrelationId::new(6).expect("correlation"),
            SkillId::from_u128(7),
            SkillRevision::new(2).expect("revision"),
            time(10),
            time(20),
            AgentInvocationArguments::MotionMoveTo(
                PlanarPose::new(FrameId::from_u128(8), 1.0, -2.0, 0.25).expect("pose"),
            ),
        )
        .expect("motion invocation");
        assert_eq!(
            decode_agent_invocation(encode_agent_invocation(motion)).expect("motion round trip"),
            motion
        );

        let gripper = AgentInvocationRequest::new(
            SessionId::from_u128(4),
            InvocationId::from_u128(9),
            CorrelationId::new(10).expect("correlation"),
            SkillId::from_u128(11),
            SkillRevision::new(3).expect("revision"),
            time(10),
            time(20),
            AgentInvocationArguments::Gripper(GripperIntent::CloseToWidth {
                width: GripperWidth::new(12.5).expect("width"),
            }),
        )
        .expect("gripper invocation");
        assert_eq!(
            decode_agent_invocation(encode_agent_invocation(gripper)).expect("gripper round trip"),
            gripper
        );
    }

    #[test]
    fn typed_invocation_rejects_missing_or_ambiguous_arguments() {
        let mut wire = agent_wire::InvokeSkill {
            session_id: id(4),
            invocation_id: id(5),
            correlation_id: id(6),
            skill_id: id(7),
            revision: 1,
            requested_at: Some(encode_timestamp(time(10))),
            deadline: Some(encode_timestamp(time(20))),
            arguments: None,
        };
        assert_eq!(
            decode_agent_invocation(wire.clone()),
            Err(AgentProtocolError::MissingField("arguments"))
        );
        wire.arguments = Some(agent_wire::invoke_skill::Arguments::Gripper(
            agent_wire::GripperCommand {
                operation: agent_wire::GripperOperation::Open as i32,
                value: 1.0,
            },
        ));
        assert_eq!(
            decode_agent_invocation(wire),
            Err(AgentProtocolError::InvalidArgument(
                "open value must be zero"
            ))
        );
    }

    #[test]
    fn accepted_progress_and_receipt_round_trip_with_public_projection() {
        let accepted = AgentInvocationAccepted::new(
            SessionId::from_u128(4),
            InvocationId::from_u128(5),
            ExecutionId::from_u128(6),
            time(11),
        )
        .expect("accepted");
        assert_eq!(
            decode_agent_invocation_accepted(encode_agent_invocation_accepted(accepted))
                .expect("accepted round trip"),
            accepted
        );

        let runtime_progress = SkillRunProgress::new(
            ExecutionId::from_u128(6),
            InvocationId::from_u128(5),
            SkillProgressVersion::from_u64(3),
            time(12),
            kinetra_core::PlanStepCount::new(2),
            kinetra_core::PlanStepCount::new(1),
            None,
            None,
            SkillRunPhase::Executing {
                step: kinetra_core::PlanStepIndex::new(1),
                child: ExecutionId::from_u128(7),
            },
        );
        let progress =
            AgentInvocationProgress::from_runtime(SessionId::from_u128(4), runtime_progress)
                .expect("progress projection");
        assert_eq!(progress.phase(), AgentInvocationPhase::Executing);
        assert_eq!(
            decode_agent_invocation_progress(encode_agent_invocation_progress(progress))
                .expect("progress round trip"),
            progress
        );

        let runtime_receipt = SkillRunReceipt::new(
            ExecutionId::from_u128(6),
            InvocationId::from_u128(5),
            SkillRunOutcome::Succeeded,
            time(20),
            kinetra_core::PlanStepCount::new(2),
            Vec::new().into_boxed_slice(),
        );
        let receipt =
            AgentInvocationReceipt::from_runtime(SessionId::from_u128(4), &runtime_receipt)
                .expect("receipt projection");
        assert_eq!(
            decode_agent_invocation_receipt(encode_agent_invocation_receipt(receipt))
                .expect("receipt round trip"),
            receipt
        );
    }

    #[test]
    fn public_progress_and_receipt_reject_unspecified_enums() {
        let progress = agent_wire::InvocationProgress {
            session_id: id(4),
            invocation_id: id(5),
            execution_id: id(6),
            version: 0,
            observed_at: Some(encode_timestamp(time(10))),
            phase: agent_wire::InvocationPhase::Unspecified as i32,
        };
        assert_eq!(
            decode_agent_invocation_progress(progress),
            Err(AgentProtocolError::InvalidArgument("invocation phase"))
        );
        let receipt = agent_wire::InvocationReceipt {
            session_id: id(4),
            invocation_id: id(5),
            execution_id: id(6),
            outcome: agent_wire::InvocationOutcome::Unspecified as i32,
            terminal_at: Some(encode_timestamp(time(10))),
            completed_primary_steps: 0,
        };
        assert_eq!(
            decode_agent_invocation_receipt(receipt),
            Err(AgentProtocolError::InvalidArgument("invocation outcome"))
        );
    }

    #[test]
    fn agent_snapshot_projection_omits_device_identity() {
        let capability = CapabilityDescriptor::new(
            CapabilityId::from_u128(9),
            kinetra_core::DeviceId::from_u128(999),
            LifecycleState::Running,
            OperatingMode::Autonomous,
            true,
        );
        let skill = SkillDescriptor::new(
            SkillId::from_u128(10),
            SkillRevision::new(1).expect("revision"),
            &[capability.capability_id()],
            SkillRequirementLimit::new(MAX_CAPABILITY_MANIFEST_REQUIREMENTS).expect("limit"),
            CancellationSupport::Supported,
        )
        .expect("skill");
        let manifest = CapabilityManifestSnapshot::new(&[capability], &[skill]).expect("manifest");
        let agent = AgentCapabilitySnapshot::from_manifest(&manifest);
        let wire = encode_agent_capability_snapshot(SessionId::from_u128(4), &agent);
        assert_eq!(wire.capabilities.len(), 1);
        assert_eq!(wire.capabilities[0].capability_id, id(9));
        assert_eq!(wire.skills.len(), 1);
    }
    fn discovery_snapshot() -> AgentCapabilitySnapshot {
        let capability = CapabilityDescriptor::new(
            CapabilityId::from_u128(9),
            kinetra_core::DeviceId::from_u128(999),
            LifecycleState::Running,
            OperatingMode::Autonomous,
            false,
        );
        let skills = [10, 11, 12].map(|id| {
            SkillDescriptor::new(
                SkillId::from_u128(id),
                SkillRevision::new(1).expect("revision"),
                &[capability.capability_id()],
                SkillRequirementLimit::new(MAX_CAPABILITY_MANIFEST_REQUIREMENTS).expect("limit"),
                CancellationSupport::Supported,
            )
            .expect("descriptor")
        });
        AgentCapabilitySnapshot::from_manifest(
            &CapabilityManifestSnapshot::new(&[capability], &skills).expect("manifest"),
        )
    }

    #[test]
    fn skill_discovery_round_trips_all_argument_families_and_preserves_digest_scope() {
        use prost::Message;
        let base = discovery_snapshot();
        assert_eq!(base.arguments_for(SkillId::from_u128(10)), None);
        let digest = base.digest();
        let profile = AgentWorldMotionProfile::new(
            FrameId::from_u128(70),
            WorldEntityConfidence::new(0.8).expect("confidence"),
        )
        .expect("profile");
        let snapshot = base
            .with_skill_arguments(&[
                (SkillId::from_u128(10), AgentSkillArguments::MotionMoveTo),
                (SkillId::from_u128(11), AgentSkillArguments::GripperCommand),
                (
                    SkillId::from_u128(12),
                    AgentSkillArguments::WorldMoveTo(profile),
                ),
            ])
            .expect("profiles");
        assert_eq!(snapshot.digest(), digest);
        let bytes =
            encode_agent_capability_snapshot(SessionId::from_u128(4), &snapshot).encode_to_vec();
        let (session, decoded) = decode_agent_capability_snapshot(
            agent_wire::CapabilitySnapshot::decode(bytes.as_slice()).expect("Protobuf"),
        )
        .expect("snapshot");
        assert_eq!(session, SessionId::from_u128(4));
        assert_eq!(decoded, snapshot);
        assert_eq!(
            decoded.arguments_for(SkillId::from_u128(12)),
            Some(AgentSkillArguments::WorldMoveTo(profile))
        );
        assert_eq!(decoded.arguments_for(SkillId::from_u128(999)), None);
        let cleared = decoded.with_skill_arguments(&[]).expect("replace routes");
        assert!(
            cleared
                .skills()
                .iter()
                .all(|skill| cleared.arguments_for(skill.skill_id()).is_none())
        );
    }

    #[test]
    fn skill_discovery_rejects_unknown_duplicate_unsorted_and_oversized_metadata() {
        let value = |id| (SkillId::from_u128(id), AgentSkillArguments::MotionMoveTo);
        for entries in [
            vec![value(0)],
            vec![value(999)],
            vec![value(10), value(10)],
            vec![value(11), value(10)],
            vec![value(10); crate::MAX_CAPABILITY_MANIFEST_SKILLS + 1],
        ] {
            assert!(discovery_snapshot().with_skill_arguments(&entries).is_err());
        }
    }

    #[test]
    fn world_discovery_rejects_invalid_frames_and_confidence() {
        use agent_wire::skill_descriptor::ArgumentProfile;
        let base = encode_agent_capability_snapshot(SessionId::from_u128(4), &discovery_snapshot());
        for frame in [Vec::new(), id(0), vec![1; 17]] {
            let mut wire = base.clone();
            wire.skills[0].argument_profile = Some(ArgumentProfile::WorldMoveTo(
                agent_wire::WorldMotionProfile {
                    control_frame_id: frame,
                    minimum_confidence: 0.8,
                },
            ));
            assert!(decode_agent_capability_snapshot(wire).is_err());
        }
        for confidence in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.01, 1.01] {
            let mut wire = base.clone();
            wire.skills[0].argument_profile = Some(ArgumentProfile::WorldMoveTo(
                agent_wire::WorldMotionProfile {
                    control_frame_id: id(70),
                    minimum_confidence: confidence,
                },
            ));
            assert!(matches!(
                decode_agent_capability_snapshot(wire),
                Err(AgentProtocolError::InvalidWorldEntity(_))
            ));
        }
        assert!(
            AgentWorldMotionProfile::new(
                FrameId::from_u128(0),
                WorldEntityConfidence::new(0.8).expect("confidence")
            )
            .is_err()
        );
    }

    fn world_request() -> AgentInvocationRequest {
        let selection = WorldEntitySelection::new(
            WorldEntityRecord::new(
                WorldEntityId::from_u128(80),
                WorldEntityClass::Landmark,
                WorldEntityGeometry::point(
                    PlanarPose::new(FrameId::from_u128(70), 1.0, 2.0, 0.5).expect("pose"),
                ),
                WorldEntityConfidence::new(0.9).expect("confidence"),
                StateVersion::new(5),
                StateSourceId::from_u128(81),
                time(1),
                time(100),
            )
            .expect("record"),
            WorldSceneRevision::new(7),
        );
        AgentInvocationRequest::new(
            SessionId::from_u128(1),
            InvocationId::from_u128(2),
            CorrelationId::new(3).expect("correlation"),
            SkillId::from_u128(4),
            SkillRevision::new(1).expect("revision"),
            time(10),
            time(90),
            AgentInvocationArguments::WorldMoveTo(selection),
        )
        .expect("request")
    }

    #[test]
    fn world_agent_arguments_round_trip_complete_selection_through_protobuf_bytes() {
        use prost::Message;
        let request = world_request();
        let bytes = encode_agent_invocation(request).encode_to_vec();
        let decoded = decode_agent_invocation(
            agent_wire::InvokeSkill::decode(bytes.as_slice()).expect("protobuf"),
        )
        .expect("World typed request");
        assert_eq!(decoded, request);
        let AgentInvocationArguments::WorldMoveTo(selection) = decoded.arguments() else {
            panic!("World argument");
        };
        assert_eq!(selection.scene_revision(), WorldSceneRevision::new(7));
        assert_eq!(selection.record().version(), StateVersion::new(5));
        assert_eq!(selection.record().source(), StateSourceId::from_u128(81));
        assert_eq!(selection.record().observed_at(), time(1));
        assert_eq!(selection.record().valid_until(), time(100));
    }

    fn mutate_world_wire(
        mutator: impl FnOnce(&mut agent_wire::WorldMoveTo),
    ) -> agent_wire::InvokeSkill {
        let mut wire = encode_agent_invocation(world_request());
        let Some(agent_wire::invoke_skill::Arguments::WorldMoveTo(selection)) =
            wire.arguments.as_mut()
        else {
            panic!("World argument");
        };
        mutator(selection);
        wire
    }

    #[test]
    fn world_agent_arguments_reject_missing_record_class_geometry_and_invalid_provenance() {
        let malformed = [
            mutate_world_wire(|s| s.entity = None),
            mutate_world_wire(|s| s.entity.as_mut().expect("record").class = 99),
            mutate_world_wire(|s| {
                s.entity.as_mut().expect("record").class =
                    agent_wire::WorldEntityClass::Object as i32;
            }),
            mutate_world_wire(|s| s.entity.as_mut().expect("record").geometry = None),
            mutate_world_wire(|s| {
                s.entity.as_mut().expect("record").geometry = Some(
                    agent_wire::world_entity::Geometry::Box(agent_wire::PlanarBox {
                        center: None,
                        half_extent_x_meters: 1.0,
                        half_extent_y_meters: 1.0,
                    }),
                );
            }),
            mutate_world_wire(|s| s.entity.as_mut().expect("record").confidence = f64::NAN),
            mutate_world_wire(|s| s.entity.as_mut().expect("record").confidence = 1.1),
            mutate_world_wire(|s| s.entity.as_mut().expect("record").entity_id = vec![0; 16]),
            mutate_world_wire(|s| s.entity.as_mut().expect("record").source_id = vec![0; 16]),
            mutate_world_wire(|s| s.entity.as_mut().expect("record").source_id = vec![1; 15]),
            mutate_world_wire(|s| s.entity.as_mut().expect("record").observed_at = None),
            mutate_world_wire(|s| {
                s.entity.as_mut().expect("record").valid_until = Some(encode_timestamp(time(0)));
            }),
        ];
        for wire in malformed {
            assert!(decode_agent_invocation(wire).is_err());
        }
    }

    #[test]
    fn world_agent_arguments_reject_expiry_extended_deadline_and_incomparable_clocks() {
        for wire in [
            mutate_world_wire(|s| {
                s.entity.as_mut().expect("record").valid_until = Some(encode_timestamp(time(10)));
            }),
            mutate_world_wire(|s| {
                s.entity.as_mut().expect("record").valid_until = Some(encode_timestamp(time(89)));
            }),
            mutate_world_wire(|s| {
                s.entity.as_mut().expect("record").observed_at = Some(encode_timestamp(time(11)));
            }),
            mutate_world_wire(|s| {
                s.entity.as_mut().expect("record").valid_until = Some(encode_timestamp(
                    Timestamp::from_nanos(ClockDomain::monotonic(2).expect("clock"), 100),
                ));
            }),
        ] {
            assert!(decode_agent_invocation(wire).is_err());
        }
        let mut inclusive = encode_agent_invocation(world_request());
        inclusive.deadline = Some(encode_timestamp(time(100)));
        assert!(decode_agent_invocation(inclusive).is_ok());
    }

    #[test]
    fn world_agent_arguments_reject_invalid_point_frame_and_geometry_scalars() {
        for field in [0, 1, 2] {
            let wire = mutate_world_wire(|selection| {
                let Some(agent_wire::world_entity::Geometry::Point(point)) =
                    selection.entity.as_mut().expect("record").geometry.as_mut()
                else {
                    panic!("point");
                };
                match field {
                    0 => point.frame_id = vec![0; 16],
                    1 => point.x_meters = f64::INFINITY,
                    _ => point.heading_radians = f64::NAN,
                }
            });
            assert!(decode_agent_invocation(wire).is_err());
        }
    }
}
