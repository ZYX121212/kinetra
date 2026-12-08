//! Domain contracts for the Kinetra Physical AI runtime.
//!
//! This crate deliberately contains no async runtime, transport, simulator,
//! model backend, or hardware-vendor dependency.

mod authority;
mod bulk;
mod device;
mod event;
mod execution;
mod gripper;
mod health;
mod id;
mod joint;
mod lifecycle;
mod model;
mod motion;
mod policy;
mod receipt;
mod resource;
mod safety;
mod semantic;
mod state;
mod state_view;
mod time;
mod transport;
mod vision;
mod world;

pub use authority::{
    AuthorityDecision, AuthorityDenied, AuthorityEvaluation, AuthorityEvaluationError,
    AuthorityGrant, AuthorityReason,
};
pub use bulk::{
    BulkDataDescriptor, BulkDataDescriptorError, BulkDataDigest, BulkDataHandle,
    BulkDataHandleError, BulkDataKind, BulkDataModelFallbackReason, BulkDataModelInput,
    BulkDataModelInputError, BulkDataModelOutcome, BulkDataModelReceipt, BulkDataModelReceiptError,
    BulkDataSchemaRevision, BulkDataSchemaRevisionError, BulkDataShape, BulkDataShapeError,
};
pub use device::{
    Device, DeviceDispatchAck, DeviceDispatchAckError, MotionDevice, MotionObservation,
};
pub use event::{
    EventCreationError, EventSequence, EventSequenceError, ExecutionEvent, ExecutionEventKind,
    ExecutionEventPayload, ExecutionEventRecordingError, ExecutionEventSink,
    RecordingHandoffFailure,
};
pub use execution::{
    CancellationDisposition, DispatchableAction, ExecutionPermit, FallbackTrigger, OrphanBehavior,
    PermitCreationError, PermitDispatchError, PermitDispatchTimeRelation, PermitEvidenceError,
    PermitScope, PermitStateEvidence, PermitSubject, PermitTimeRelation, PermitUseError,
    PermitUseLimit, PermitValidity, PermittedAction, PermittedActionEvidence,
};
pub use gripper::{
    GripperAction, GripperDevice, GripperForce, GripperIntent, GripperIntentBinding,
    GripperObservation, GripperValueError, GripperVelocity, GripperWidth,
    validate_gripper_observation_time,
};
pub use health::{Health, HealthStatus};
pub use id::{
    ActionId, AuthorityId, CapabilityId, CorrelationId, DeviceId, EpisodeId, EventId, ExecutionId,
    FrameId, InferenceId, IntentId, InvocationId, ModelBackendId, ModelExecutionTargetId, ModelId,
    PolicyId, PrincipalId, ResourceId, ResourceOwnerId, RuntimeGenerationId, RuntimeId,
    SafetyRuleId, SessionId, SkillId, StateFieldId, StateSourceId, TaskId, WorldEntityId,
};
pub use joint::{
    JointAction, JointAngle, JointCommandEvidence, JointCommandEvidenceError, JointCurrent,
    JointDevice, JointDeviceCompletion, JointDeviceFailure, JointIntent, JointLimits,
    JointObservation, JointState, JointValueError, JointVelocity,
};
pub use lifecycle::{LifecycleState, LifecycleTransitionError};
pub use model::{
    BoundModelStateInput, BoundModelStateOutput, BoundModelStateOutputError, ModelArtifactDigest,
    ModelBackendFailure, ModelBackendFailureCode, ModelDeploymentAction,
    ModelDeploymentFailureReason, ModelDeploymentHistory, ModelDeploymentHistoryError,
    ModelDeploymentLeaseEvidence, ModelDeploymentOutcome, ModelDeploymentReceipt,
    ModelDeploymentReceiptError, ModelDeploymentReceiptSink, ModelDeploymentRecordingError,
    ModelDeploymentRecordingStatus, ModelDeploymentSnapshot, ModelDeploymentUseError,
    ModelDescriptor, ModelDescriptorError, ModelEligibilityError, ModelEligibilityEvidence,
    ModelExecutionResourceRequirement, ModelFallback, ModelFallbackSelection, ModelHealth,
    ModelHealthError, ModelInferenceBackend, ModelInferenceOutcome, ModelInferenceRejectionReason,
    ModelLatencyContract, ModelLifecycleError, ModelLifecycleState, ModelLifecycleTransition,
    ModelLineageField, ModelPolicySelection, ModelResourceEligibilityError, ModelResourceLeaseSet,
    ModelResourceRequirement, ModelResourceRole, ModelRevision, ModelRevisionError,
    ModelRuntimeRequirements, ModelStateInferenceBackend, ModelStateInput, ModelStateInputError,
    ModelStatePayload, ModelValidationEvidence, MotionModelInput, MotionModelInputError,
    MotionModelOutput, MotionModelOutputError, MotionModelReceipt,
};
pub use motion::{
    MotionAction, MotionField, MotionIntent, MotionValueError, PlanarPose, PlanarVelocity,
    WorldMotionCheck, WorldMotionCheckDecision, WorldMotionCheckFailure, WorldMotionCheckStage,
    WorldMotionIntent, WorldMotionIntentError,
};
pub use policy::PolicyOutput;
pub use receipt::{
    CancellationReason, DeviceObservation, ExecutionFailureReason, ExecutionReceipt,
    ExecutionReceiptError, ExecutionStage, ExecutionTerminalReceipt, ExecutionTerminalReceiptError,
    ExecutionTermination, ReceiptEvidenceField, ReceiptTimeRelation, VerificationConclusion,
    VerificationEvidence,
};
pub use resource::{
    ResourceCapacity, ResourceDescriptor, ResourceGeneration, ResourceKind, ResourceLease,
    ResourceLeaseError, ResourceRequest, ResourceRequestError, ResourceShareMode,
};
pub use safety::{
    CommandBlocked, CommandSafetyDecision, EmergencyStopLatch, IntentSafetyDecision,
    SafetyApprovedAction, SafetyEvaluation, SafetyFinding, SafetyReason,
};
pub use semantic::{
    BoundMotionChildEvidence, BoundMotionPlanStepEvidence, CancellationSupport,
    CapabilityAvailability, CapabilityAvailabilityError, CapabilityDescriptor, CapabilityEvidence,
    CapabilityStatus, CapabilityUnavailableReason, ChildIdentityReservation, ChildLedgerEntry,
    ChildRole, ChildStatus, ConfigurationRevision, IntentProposal, IntentProposalError,
    OperatingMode, ParentStopCause, PlanStep, PlanStepCount, PlanStepIndex, PlannedSkill,
    RecoveryDirective, Skill, SkillChildSettlementKind, SkillContext, SkillContextError,
    SkillDescriptor, SkillDescriptorError, SkillPlan, SkillPlanBuilder, SkillPlanError,
    SkillPlanLimit, SkillPlanningContext, SkillPlanningContextError, SkillProgressError,
    SkillProgressVersion, SkillRequirementLimit, SkillRevision, SkillRevisionError,
    SkillRunIdentity, SkillRunOutcome, SkillRunPhase, SkillRunProgress, SkillRunReceipt,
};
pub use semantic::{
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
pub use semantic::{
    DanceCandidate, DanceCandidateScope, DanceCue, DanceTaskDeclaration, LearningContractError,
    LearningReference, MAX_DANCE_CUES, MAX_DANCE_DURATION, TaskBudgetContract,
};
pub use semantic::{
    KnowledgeAttribution, KnowledgeStatement, KnowledgeTopic, MAX_KNOWLEDGE_REVISIONS,
    MAX_KNOWLEDGE_TEXT_BYTES, MAX_MEMORY_BODY_BYTES, MAX_MEMORY_HITS, MAX_MEMORY_QUERIES_PER_TASK,
    MAX_MEMORY_QUERY_BYTES, MAX_MEMORY_RECORDS, MAX_MEMORY_SOURCES, MAX_MEMORY_TAGS,
    MemoryConditions, MemoryContractError, MemoryEvidence, MemoryExclusions, MemoryId, MemoryKind,
    MemoryQuery, MemoryRecord, MemoryRetention, MemoryRetentionStatus, MemoryRevision, MemoryScope,
    MemorySearchTerms, MemorySnapshot, MemorySource, MemorySourceKind, MemorySourceReference,
    MemorySourceStatus, MemoryTombstone, RobotId,
};
pub use semantic::{
    LearningContextError, LearningContextInput, LearningContextMemory, LearningContextPacket,
    LearningContextPhase, LearningContextSource, LearningContextSourceKind,
    MAX_LEARNING_CONTEXT_SOURCE_BYTES, MAX_LEARNING_CONTEXT_SOURCES,
};
pub use semantic::{
    MAX_TASK_VISIT_TARGETS, TaskContractError, TaskDeclaration, TaskIdentity, TaskLimits,
    VisitAndReturnGoal,
};
pub use state::{
    StateFreshnessError, StateSnapshot, StateSnapshotError, StateVersion, StateVersionError,
};
pub use state_view::{
    MAX_BOUND_STATE_FIELDS, StateFieldLineage, StateViewBinding, StateViewLineage,
    StateViewLineageError,
};
pub use time::{ClockDomain, ClockId, ClockKind, TimeError, Timestamp};
pub use transport::{
    BulkDataNamespace, BulkDataPoolGeneration, BulkDataTransportFallbackReason,
    BulkDataTransportOutcome, BulkDataTransportReceipt, BulkDataTransportReceiptError,
    BulkDataTransportReference, BulkDataTransportValidationError, MAX_MODEL_STATE_TRANSPORT_FIELDS,
    ModelStateTransportInput, ModelStateTransportInputError, ModelStateTransportLineage,
    ModelStateTransportLineageError, ModelStateTransportOutcome, ModelStateTransportReceipt,
    ModelStateTransportReceiptError,
};
pub use vision::{
    CalibratedImageRegion, CalibrationAcceptance, CalibrationAcceptanceChange,
    CalibrationAcceptanceHistory, CalibrationHistoryError, CalibrationInvalidationReason,
    ImagePixel, ImageRectification, LANDMARK_IMAGE_BYTES, LANDMARK_IMAGE_SIDE,
    LANDMARK_TENSOR_BYTES, LandmarkImage, LandmarkPixelDetection, MAX_CALIBRATION_HISTORY,
    PlanarCalibrationId, PlanarImageCalibration, PlanarImageCalibrationSpec, VisionContractError,
    VisionPreparationEvidence, VisualModelStatePayload, VisualMotionCheck,
    VisualMotionCheckDecision, VisualMotionCheckFailure, VisualProjectionEvidence,
    VisualPublicationProfile, WorldVisualPublication,
};
pub use world::{
    MAX_WORLD_FRAME_ENTITIES, WorldEntityClass, WorldEntityConfidence, WorldEntityGeometry,
    WorldEntityInvalidation, WorldEntityInvalidationError, WorldEntityInvalidationReason,
    WorldEntityRecord, WorldEntitySelection, WorldEntityValueError, WorldFrameEntity,
    WorldFrameError, WorldFrameMetadata, WorldModelPublication, WorldModelPublicationError,
    WorldSceneRevision, WorldSceneRevisionError,
};

pub use semantic::{TaskGoalObservation, TaskGoalObservationError};
