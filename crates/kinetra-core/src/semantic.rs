//! Typed skill and capability contracts at the agent-facing runtime boundary.

mod context;
pub use context::{
    ContextActivePlan, ContextBulkReference, ContextCapability, ContextCapabilityStatus,
    ContextConfidenceStatus, ContextConfigurationRequirement, ContextContractError,
    ContextFrameStatus, ContextId, ContextMemory, ContextMemoryCharge, ContextMemoryData,
    ContextMemoryEntry, ContextMemoryExclusion, ContextMemoryHealth, ContextMemoryUnavailable,
    ContextMemoryUse, ContextOmissions, ContextPacket, ContextPacketInput, ContextReceiptOutcome,
    ContextReceiptReference, ContextReceiptSource, ContextRecordReference, ContextRobotState,
    ContextSceneStatus, ContextTaskPhase, ContextTaskProgress, ContextTaskUsage,
    ContextTemporalStatus, ContextWorldEntity, MAX_CONTEXT_BULK_REFERENCES, MAX_CONTEXT_BYTES,
    MAX_CONTEXT_CAPABILITIES, MAX_CONTEXT_INPUT_TOKENS, MAX_CONTEXT_OUTPUT_TOKENS,
    MAX_CONTEXT_RECEIPTS, MAX_CONTEXT_SCAN, MAX_CONTEXT_TASK_TOKENS, MAX_CONTEXT_WORLD_ENTITIES,
};
pub use context::{
    LearningContextError, LearningContextInput, LearningContextMemory, LearningContextPacket,
    LearningContextPhase, LearningContextSource, LearningContextSourceKind,
    MAX_LEARNING_CONTEXT_SOURCE_BYTES, MAX_LEARNING_CONTEXT_SOURCES,
};

mod capability;
mod learning;
mod memory;
pub use memory::{
    KnowledgeAttribution, KnowledgeStatement, KnowledgeTopic, MAX_KNOWLEDGE_REVISIONS,
    MAX_KNOWLEDGE_TEXT_BYTES, MAX_MEMORY_BODY_BYTES, MAX_MEMORY_HITS, MAX_MEMORY_QUERIES_PER_TASK,
    MAX_MEMORY_QUERY_BYTES, MAX_MEMORY_RECORDS, MAX_MEMORY_SOURCES, MAX_MEMORY_TAGS,
    MemoryConditions, MemoryContractError, MemoryEvidence, MemoryExclusions, MemoryId, MemoryKind,
    MemoryQuery, MemoryRecord, MemoryRetention, MemoryRetentionStatus, MemoryRevision, MemoryScope,
    MemorySearchTerms, MemorySnapshot, MemorySource, MemorySourceKind, MemorySourceReference,
    MemorySourceStatus, MemoryTombstone, RobotId,
};
mod plan;
mod skill;
mod task;

pub use learning::{
    DanceCandidate, DanceCandidateScope, DanceCue, DanceTaskDeclaration, LearningContractError,
    LearningReference, MAX_DANCE_CUES, MAX_DANCE_DURATION, TaskBudgetContract,
};

pub use capability::{
    CapabilityAvailability, CapabilityAvailabilityError, CapabilityDescriptor, CapabilityEvidence,
    CapabilityStatus, CapabilityUnavailableReason, ConfigurationRevision, OperatingMode,
};
pub use plan::{
    BoundMotionChildEvidence, BoundMotionPlanStepEvidence, ChildIdentityReservation,
    ChildLedgerEntry, ChildRole, ChildStatus, ParentStopCause, PlanStep, PlanStepCount,
    PlanStepIndex, PlannedSkill, RecoveryDirective, SkillChildSettlementKind, SkillPlan,
    SkillPlanBuilder, SkillPlanError, SkillPlanLimit, SkillPlanningContext,
    SkillPlanningContextError, SkillProgressError, SkillProgressVersion, SkillRunIdentity,
    SkillRunOutcome, SkillRunPhase, SkillRunProgress, SkillRunReceipt,
};
pub use skill::{
    CancellationSupport, IntentProposal, IntentProposalError, Skill, SkillContext,
    SkillContextError, SkillDescriptor, SkillDescriptorError, SkillRequirementLimit, SkillRevision,
    SkillRevisionError,
};

pub use task::{
    MAX_TASK_VISIT_TARGETS, TaskContractError, TaskDeclaration, TaskIdentity, TaskLimits,
    VisitAndReturnGoal,
};

mod goal_observation;
pub use goal_observation::{TaskGoalObservation, TaskGoalObservationError};
