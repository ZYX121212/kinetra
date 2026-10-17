//! Trusted execution orchestration for Kinetra.
//!
//! The runtime will coordinate state, authority, safety, policies, devices,
//! receipts, and episodes without depending on concrete hardware, simulation,
//! model, or transport implementations.

pub use semantic::{
    ContextAssembler, ContextAssemblyInput, ContextMemoryConflict, ContextMemoryInput,
    ContextMemoryReadView, MAX_CONTEXT_ASSEMBLY_DURATION, TaskContextAssemblyError,
};
mod bulk;
mod bulk_registry;
mod gripper;
mod gripper_execution;
mod joint;
mod model;
mod orchestration;
mod policy;
mod recording;
mod replay;
mod resource;
mod safety;
mod semantic;
pub use semantic::{CompiledDance, CompiledDanceCue, DanceCompileError, PlanarDanceBody};
pub use semantic::{
    DanceEvidenceStage, DanceTrialCueIdentity, DanceTrialError, DanceTrialEvaluator,
    DanceTrialReport,
};
mod state_store;
mod verification;
mod world_entities;

pub use bulk::{
    BulkDataAcquireError, BulkDataModelBuffer, BulkDataModelReadError, BulkDataModelSchema,
    BulkDataModelSchemaError, BulkDataModelSchemaField, BulkDataModelValidationError, BulkDataPool,
    BulkDataPoolConfigError, BulkDataPublishError, BulkDataReadError, BulkDataReadLease,
    BulkDataWriteError, BulkDataWriteLease,
};
pub use bulk_registry::{
    BulkDataCleanupBatch, BulkDataCleanupOutcome, BulkDataRegistryConfigError,
    BulkDataRegistryError, BulkDataSegmentRegistry, BulkDataSegmentState,
};
pub use gripper::{GripperSafetyConfigError, GripperSafetyConfigField, GripperSafetyRuntime};
pub use gripper_execution::{
    GripperAdmissionConfig, GripperCancellationRequest, GripperCancellationStatus,
    GripperDispatchTiming, GripperExecutionError, GripperExecutionField,
    GripperExecutionOrchestrator, GripperExecutionPhase, GripperExecutionReceipt,
    GripperExecutionRequest, GripperFallbackTiming, GripperResourceStatus, GripperStepOutcome,
    GripperTimeRelation, GripperTimingError, GripperVerificationTiming, GripperWatchdogStatus,
};
pub use joint::{
    JointCommandFlight, JointCompletionError, JointCompletionProgress, JointCompletionRouter,
    JointDegradedCapture, JointExecution, JointExecutionError, JointExecutionWatchdog,
    JointFaultSnapshot, JointFlightError, JointFlightPhase, JointFlightSnapshot,
    JointFlightTimeout, JointPendingCompletion, JointPreparationConfig, JointPreparationError,
    JointPreparationEvidence, JointRecordedStartError, JointRecording, JointRecordingError,
    JointSafetyConfigError, JointSafetyRuntime, JointSkill, JointSkillRequest,
    JointSkillRequestError, JointSubmissionError, JointVerification, JointVerificationConfigError,
    JointVerificationError, JointVerificationGoal, JointVerificationMismatch, JointVerifier,
    JointWatchdogCause, JointWatchdogConfigError, JointWatchdogError, JointWatchdogStatus,
    PreparedJointExecution,
};
pub use model::{
    HeterogeneousModelRunError, ModelDeploymentManager, ModelDeploymentManagerError,
    ModelLoadTiming, ModelRegistry, ModelRegistryCapacity, ModelRegistryError, ModelRunnerError,
    ModelUnloadTiming, MotionInferenceRunner,
};
pub use orchestration::{
    MotionAdmissionConfig, MotionCancellationRequest, MotionCancellationStatus, MotionControlCycle,
    MotionControlCycleStatus, MotionControlLoop, MotionControlLoopError, MotionControlOperation,
    MotionControlOperationKind, MotionControlProgress, MotionControlTimingError,
    MotionControlTimingRelation, MotionCycleTiming, MotionExecutionError, MotionExecutionField,
    MotionExecutionOrchestrator, MotionExecutionPhase, MotionExecutionReceipt,
    MotionExecutionRequest, MotionFallbackTiming, MotionObservationProgress, MotionPolicyDeadline,
    MotionPolicyDeadlineError, MotionStepOutcome, MotionSupervisor, MotionSupervisorCadence,
    MotionSupervisorCadenceError, MotionSupervisorError, MotionSupervisorStatus,
    MotionSupervisorTick, MotionTimingError, MotionTimingRelation, MotionVerificationTiming,
    SessionLease, SessionLeaseError, VisualCalibrationAcceptanceError, VisualCalibrationSource,
    WatchdogStatus, WorldMotionExecutionOrchestrator, WorldMotionPreconditionError,
    WorldMotionProfile, WorldMotionProjection, WorldMotionVerificationProgress,
};
pub use policy::{
    AngularControllerConfig, LinearControllerConfig, MoveToPolicy, MoveToPolicyError,
    PolicyConfigError, PolicyConfigField,
};
pub use recording::{
    BoundedEventRecorder, EventBufferCapacity, EventLoss, RecordOutcome, RecordedEvents,
    RecorderError,
};
pub use replay::{
    CalibrationHistoryReplayError, CalibrationSourceHistory, CausalReplay, DeploymentReplayError,
    DeploymentReplaySummary, JointReplayConfig, MAX_WORLD_CATALOG_REPLAY_EVENTS,
    ModelReplayViolation, ReplayError, ReplayEvidenceField, ReplayPermitField, ReplayPhase,
    ReplaySummary, VisualWorldReplayError, WorldCatalogReplay, WorldCatalogReplayError,
    WorldHistoryReplayError, WorldReplayConfig, WorldReplayViolation, WorldSourceHistory,
};
pub use resource::{ResourceBundleField, ResourceRegistry, ResourceRegistryError};

pub use safety::{
    MotionSafetyRuntime, SafetyRuleConfigError, SafetyRuleConfigField, VelocityLimitRule,
    WorkspaceLimitRule,
};
pub use semantic::{
    AgentCapability, AgentCapabilitySnapshot, AgentEdge, AgentEdgeError, AgentInvocationHandle,
    AgentInvocationStatus, AgentSession, AgentSessionError, AgentSessionRevocation,
    AgentSkillRequest, BoundChild, BoundSkillPlan, CapabilityRegistry, ChildSettlement,
    ChildSettlementError, ChildSettlementKind, GripperSkill, GripperSkillBridge,
    GripperSkillBridgeError, GripperSkillInvocation, GripperSkillRequest,
    MotionChildSettlementAdapter, MotionSkillBridge, MotionSkillBridgeError, MotionSkillInvocation,
    MotionSkillRequest, MoveSequenceInvocation, MoveSequenceSkill, MoveToSkill, PlanBindingError,
    RegistryCapacity, RegistryError, RegistryKind, SkillCausalReplay, SkillCoordinatorError,
    SkillPlanCancellationRequest, SkillPlanCoordinator, SkillRegistry, SkillReplayError,
    SkillReplayField, SkillReplaySummary, SkillRunLease, SkillRunLeaseError, WorldChildOutcome,
    WorldChildSettlementAdapter, WorldMotionSkillBridge, WorldMotionSkillBridgeError,
    WorldMotionSkillError, WorldMotionSkillInvocation, WorldMotionSkillRequest, WorldMoveToSkill,
};
pub use state_store::{
    BoundedStateStore, RobotStateStore, RobotStateView, StateFieldDescriptor, StateFieldLineage,
    StateReadOutcome, StateStoreError, StateViewBinding, StateViewError, StateViewLineage,
    StateViewLineageError, StateViewPolicy, WorldStateStore, WorldStateView,
};
pub use verification::{
    GripperBoundStatus, GripperMismatch, GripperVerification, GripperVerificationConfig,
    GripperVerificationConfigError, GripperVerificationError, GripperVerificationMetric,
    GripperVerifier, MotionBoundStatus, MotionMismatch, MotionVerification,
    MotionVerificationConfig, MotionVerificationConfigError, MotionVerificationError,
    MotionVerificationMetric, MotionVerifier,
};
pub use world_entities::{
    WorldEntityCatalog, WorldEntityCatalogError, WorldEntityRecords, WorldEntityView,
};

/// Autonomous task work remains bounded across model and plan revisions.
pub use semantic::{
    MAX_TASK_JOURNAL_RECORDS, MAX_TASK_MEMORY_QUERIES, TaskBudgetError, TaskContextReadReservation,
    TaskJournal, TaskJournalError, TaskJournalRecord, TaskJournalReplay, TaskMemoryReadError,
    TaskMemoryReadReservation, TaskPlanCoordinator, TaskPlanError, TaskPlanPhase, TaskReplayError,
    TaskReplayInput, TaskReplayOperation, TaskReplayOperationInput, TaskReplayOperationRecord,
    TaskReplayPlan, TaskReplayRecord, TaskReplaySummary, TaskReplayWorldContext, TaskTransition,
    TaskWorkBudget, TaskWorkKind, TaskWorkReservation, TaskWorldActivationError,
};

pub use semantic::{
    MemoryEpisodeBinding, MemoryEpisodeError, MemoryEpisodeProjection, MemoryExclusions,
    MemoryIndex, MemoryIndexError, MemoryKnowledgeError, MemoryKnowledgeProjection, MemoryResult,
    MemoryTaskError, MemoryTaskProjection, MemoryWorldEpisodeBinding,
};
pub use semantic::{VisitAndReturnEvaluator, VisitGoalConfig, VisitGoalError, VisitTaskCompletion};
