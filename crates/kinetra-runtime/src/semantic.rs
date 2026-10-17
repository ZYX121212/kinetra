//! Bounded local registries for skill and capability discovery.

pub use autonomy::{
    ContextAssembler, ContextAssemblyInput, ContextMemoryConflict, ContextMemoryInput,
    ContextMemoryReadView, MAX_CONTEXT_ASSEMBLY_DURATION, TaskContextAssemblyError,
};
use std::{error::Error, fmt};

use kinetra_core::{
    CapabilityAvailability, CapabilityAvailabilityError, CapabilityDescriptor, CapabilityEvidence,
    CapabilityId, SkillDescriptor, SkillId, SkillRequirementLimit, Timestamp,
};

mod agent;
mod autonomy;
mod dance;
pub use dance::{CompiledDance, CompiledDanceCue, DanceCompileError, PlanarDanceBody};
mod dance_trial;
pub use dance_trial::{
    DanceEvidenceStage, DanceTrialCueIdentity, DanceTrialError, DanceTrialEvaluator,
    DanceTrialReport,
};
mod gripper;
mod motion;
mod motion_plan;
mod plan;
mod plan_replay;
mod world_motion;

pub use world_motion::{
    WorldMotionSkillBridge, WorldMotionSkillBridgeError, WorldMotionSkillError,
    WorldMotionSkillInvocation, WorldMotionSkillRequest, WorldMoveToSkill,
};

pub use agent::{
    AgentEdge, AgentEdgeError, AgentInvocationHandle, AgentInvocationStatus, AgentSession,
    AgentSessionError, AgentSessionRevocation, AgentSkillRequest,
};
pub use gripper::{
    GripperSkill, GripperSkillBridge, GripperSkillBridgeError, GripperSkillInvocation,
    GripperSkillRequest,
};
pub use motion::{
    MotionSkillBridge, MotionSkillBridgeError, MotionSkillInvocation, MotionSkillRequest,
    MoveToSkill,
};
pub use motion_plan::{MoveSequenceInvocation, MoveSequenceSkill};
pub use plan::{
    BoundChild, BoundSkillPlan, ChildSettlement, ChildSettlementError, ChildSettlementKind,
    MotionChildSettlementAdapter, PlanBindingError, SkillCoordinatorError,
    SkillPlanCancellationRequest, SkillPlanCoordinator, SkillRunLease, SkillRunLeaseError,
    WorldChildOutcome, WorldChildSettlementAdapter,
};
pub use plan_replay::{SkillCausalReplay, SkillReplayError, SkillReplayField, SkillReplaySummary};

/// Public, capability-limited description exposed to an Agent.
///
/// Device identities and handles are deliberately absent. An Agent can learn
/// what semantic effect is available, but cannot address the actuator that
/// implements it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AgentCapability {
    capability_id: CapabilityId,
    required_lifecycle: kinetra_core::LifecycleState,
    required_mode: kinetra_core::OperatingMode,
    requires_configuration: bool,
}

impl AgentCapability {
    /// Creates a public capability projection from private registration data.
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

    /// Returns the lifecycle prerequisite.
    #[must_use]
    pub const fn required_lifecycle(self) -> kinetra_core::LifecycleState {
        self.required_lifecycle
    }

    /// Returns the operating-mode prerequisite.
    #[must_use]
    pub const fn required_mode(self) -> kinetra_core::OperatingMode {
        self.required_mode
    }

    /// Returns whether configuration evidence is required.
    #[must_use]
    pub const fn requires_configuration(self) -> bool {
        self.requires_configuration
    }
}

/// Immutable, deterministically ordered discovery snapshot for Agent callers.
///
/// The snapshot contains semantic capabilities and skill descriptors only; it
/// never contains a [`DeviceId`](kinetra_core::DeviceId), device object, or
/// actuator handle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentCapabilitySnapshot {
    capabilities: Box<[AgentCapability]>,
    skills: Box<[SkillDescriptor]>,
}

impl AgentCapabilitySnapshot {
    fn from_registries(capabilities: &CapabilityRegistry, skills: &SkillRegistry) -> Self {
        let capabilities = capabilities
            .descriptors()
            .copied()
            .map(AgentCapability::from_descriptor)
            .collect::<Vec<_>>()
            .into_boxed_slice();
        let skills = skills
            .descriptors()
            .cloned()
            .collect::<Vec<_>>()
            .into_boxed_slice();
        Self {
            capabilities,
            skills,
        }
    }

    /// Returns semantic capabilities in stable capability-ID order.
    #[must_use]
    pub fn capabilities(&self) -> &[AgentCapability] {
        &self.capabilities
    }

    /// Returns skill descriptors in stable skill-ID order.
    #[must_use]
    pub fn skills(&self) -> &[SkillDescriptor] {
        &self.skills
    }
}

/// Non-zero fixed storage capacity for a semantic registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RegistryCapacity(usize);

impl RegistryCapacity {
    /// Creates a non-zero fixed registry capacity.
    ///
    /// # Errors
    ///
    /// Returns [`RegistryError::ZeroCapacity`] when `value` is zero.
    pub const fn new(value: usize) -> Result<Self, RegistryError> {
        if value == 0 {
            Err(RegistryError::ZeroCapacity)
        } else {
            Ok(Self(value))
        }
    }

    /// Returns the fixed slot count.
    #[must_use]
    pub const fn get(self) -> usize {
        self.0
    }
}

/// Identifies the bounded registry that rejected an operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RegistryKind {
    /// Registry of semantic capability descriptors.
    Capability,
    /// Registry of skill discovery descriptors.
    Skill,
}

/// Failure to construct or mutate a bounded semantic registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegistryError {
    /// Fixed registry capacity must be non-zero.
    ZeroCapacity,
    /// A capability identity is already registered.
    DuplicateCapability(CapabilityId),
    /// A skill identity is already registered.
    DuplicateSkill(SkillId),
    /// No fixed slot remains in the named registry.
    CapacityExhausted(RegistryKind),
    /// A skill declares more requirements than this registry permits.
    RequirementLimitExceeded {
        /// Actual declared requirement count.
        actual: usize,
        /// Registry limit.
        limit: usize,
    },
    /// A skill references a capability that is not locally registered.
    UnknownCapabilityDependency(CapabilityId),
}

impl fmt::Display for RegistryError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroCapacity => {
                formatter.write_str("semantic registry capacity must be non-zero")
            }
            Self::DuplicateCapability(capability_id) => {
                write!(formatter, "duplicate capability {capability_id}")
            }
            Self::DuplicateSkill(skill_id) => write!(formatter, "duplicate skill {skill_id}"),
            Self::CapacityExhausted(kind) => write!(formatter, "{kind:?} registry is full"),
            Self::RequirementLimitExceeded { actual, limit } => write!(
                formatter,
                "skill has {actual} requirements but registry limit is {limit}"
            ),
            Self::UnknownCapabilityDependency(capability_id) => {
                write!(formatter, "unknown capability dependency {capability_id}")
            }
        }
    }
}

impl Error for RegistryError {}

/// Fixed-capacity local registry of capability descriptors.
#[derive(Debug)]
pub struct CapabilityRegistry {
    len: usize,
    slots: Box<[Option<CapabilityDescriptor>]>,
}

impl CapabilityRegistry {
    /// Allocates every descriptor slot during construction.
    #[must_use]
    pub fn new(capacity: RegistryCapacity) -> Self {
        Self {
            len: 0,
            slots: (0..capacity.get()).map(|_| None).collect(),
        }
    }

    /// Registers one descriptor in deterministic capability-ID order.
    ///
    /// # Errors
    ///
    /// Returns [`RegistryError::DuplicateCapability`] or
    /// [`RegistryError::CapacityExhausted`] without changing the registry.
    pub fn register(&mut self, descriptor: CapabilityDescriptor) -> Result<(), RegistryError> {
        let capability_id = descriptor.capability_id();
        let insertion = self.capability_insertion_index(capability_id)?;
        if self.len == self.slots.len() {
            return Err(RegistryError::CapacityExhausted(RegistryKind::Capability));
        }
        for index in (insertion..self.len).rev() {
            self.slots[index + 1] = self.slots[index].take();
        }
        self.slots[insertion] = Some(descriptor);
        self.len += 1;
        Ok(())
    }

    /// Looks up one descriptor locally without allocation.
    #[must_use]
    pub fn get(&self, capability_id: CapabilityId) -> Option<&CapabilityDescriptor> {
        self.descriptors()
            .find(|descriptor| descriptor.capability_id() == capability_id)
    }

    /// Iterates descriptors in deterministic capability-ID order.
    pub fn descriptors(&self) -> impl Iterator<Item = &CapabilityDescriptor> {
        self.slots[..self.len].iter().filter_map(Option::as_ref)
    }

    /// Evaluates local evidence or returns a typed unknown-capability result.
    ///
    /// # Errors
    ///
    /// Returns [`CapabilityAvailabilityError`] when timestamps are incoherent.
    pub fn evaluate(
        &self,
        capability_id: CapabilityId,
        evidence: CapabilityEvidence,
        evaluated_at: Timestamp,
    ) -> Result<CapabilityAvailability, CapabilityAvailabilityError> {
        match self.get(capability_id) {
            Some(descriptor) => descriptor.evaluate(evidence, evaluated_at),
            None => Ok(CapabilityAvailability::unknown(capability_id, evaluated_at)),
        }
    }

    /// Builds a capability-limited projection together with registered skills.
    #[must_use]
    pub fn snapshot(&self, skills: &SkillRegistry) -> AgentCapabilitySnapshot {
        AgentCapabilitySnapshot::from_registries(self, skills)
    }

    /// Returns the registered descriptor count.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.len
    }

    /// Returns whether no descriptors are registered.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Returns the fixed descriptor capacity.
    #[must_use]
    pub fn capacity(&self) -> usize {
        self.slots.len()
    }

    fn capability_insertion_index(
        &self,
        capability_id: CapabilityId,
    ) -> Result<usize, RegistryError> {
        for (index, descriptor) in self.descriptors().enumerate() {
            if descriptor.capability_id() == capability_id {
                return Err(RegistryError::DuplicateCapability(capability_id));
            }
            if descriptor.capability_id() > capability_id {
                return Ok(index);
            }
        }
        Ok(self.len)
    }
}

/// Fixed-capacity local registry of immutable skill discovery metadata.
#[derive(Debug)]
pub struct SkillRegistry {
    len: usize,
    requirement_limit: SkillRequirementLimit,
    slots: Box<[Option<SkillDescriptor>]>,
}

impl SkillRegistry {
    /// Allocates every descriptor slot during construction.
    #[must_use]
    pub fn new(capacity: RegistryCapacity, requirement_limit: SkillRequirementLimit) -> Self {
        Self {
            len: 0,
            requirement_limit,
            slots: (0..capacity.get()).map(|_| None).collect(),
        }
    }

    /// Registers one skill after atomically validating all dependencies.
    ///
    /// # Errors
    ///
    /// Rejects duplicates, capacity exhaustion, requirements over the registry
    /// limit, or unknown capability dependencies without partial mutation.
    pub fn register(
        &mut self,
        descriptor: SkillDescriptor,
        capabilities: &CapabilityRegistry,
    ) -> Result<(), RegistryError> {
        let skill_id = descriptor.skill_id();
        let insertion = self.skill_insertion_index(skill_id)?;
        if self.len == self.slots.len() {
            return Err(RegistryError::CapacityExhausted(RegistryKind::Skill));
        }
        if descriptor.required_capabilities().len() > self.requirement_limit.get() {
            return Err(RegistryError::RequirementLimitExceeded {
                actual: descriptor.required_capabilities().len(),
                limit: self.requirement_limit.get(),
            });
        }
        if let Some(unknown) = descriptor
            .required_capabilities()
            .iter()
            .copied()
            .find(|capability_id| capabilities.get(*capability_id).is_none())
        {
            return Err(RegistryError::UnknownCapabilityDependency(unknown));
        }
        for index in (insertion..self.len).rev() {
            self.slots[index + 1] = self.slots[index].take();
        }
        self.slots[insertion] = Some(descriptor);
        self.len += 1;
        Ok(())
    }

    /// Looks up one skill descriptor locally without allocation.
    #[must_use]
    pub fn get(&self, skill_id: SkillId) -> Option<&SkillDescriptor> {
        self.descriptors()
            .find(|descriptor| descriptor.skill_id() == skill_id)
    }

    /// Iterates descriptors in deterministic skill-ID order.
    pub fn descriptors(&self) -> impl Iterator<Item = &SkillDescriptor> {
        self.slots[..self.len].iter().filter_map(Option::as_ref)
    }

    /// Returns the registered descriptor count.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.len
    }

    /// Returns whether no descriptors are registered.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Returns the fixed descriptor capacity.
    #[must_use]
    pub fn capacity(&self) -> usize {
        self.slots.len()
    }

    /// Returns the maximum requirements accepted for one descriptor.
    #[must_use]
    pub const fn requirement_limit(&self) -> SkillRequirementLimit {
        self.requirement_limit
    }

    fn skill_insertion_index(&self, skill_id: SkillId) -> Result<usize, RegistryError> {
        for (index, descriptor) in self.descriptors().enumerate() {
            if descriptor.skill_id() == skill_id {
                return Err(RegistryError::DuplicateSkill(skill_id));
            }
            if descriptor.skill_id() > skill_id {
                return Ok(index);
            }
        }
        Ok(self.len)
    }
}

#[cfg(test)]
mod tests;

pub use autonomy::{
    MAX_TASK_JOURNAL_RECORDS, MAX_TASK_MEMORY_QUERIES, TaskBudgetError, TaskContextReadReservation,
    TaskJournal, TaskJournalError, TaskJournalRecord, TaskJournalReplay, TaskMemoryReadError,
    TaskMemoryReadReservation, TaskPlanCoordinator, TaskPlanError, TaskPlanPhase, TaskReplayError,
    TaskReplayInput, TaskReplayOperation, TaskReplayOperationInput, TaskReplayOperationRecord,
    TaskReplayPlan, TaskReplayRecord, TaskReplaySummary, TaskReplayWorldContext, TaskTransition,
    TaskWorkBudget, TaskWorkKind, TaskWorkReservation, TaskWorldActivationError,
};

pub use autonomy::{
    MemoryEpisodeBinding, MemoryEpisodeError, MemoryEpisodeProjection, MemoryExclusions,
    MemoryIndex, MemoryIndexError, MemoryKnowledgeError, MemoryKnowledgeProjection, MemoryResult,
    MemoryTaskError, MemoryTaskProjection, MemoryWorldEpisodeBinding,
};
pub use autonomy::{VisitAndReturnEvaluator, VisitGoalConfig, VisitGoalError, VisitTaskCompletion};
