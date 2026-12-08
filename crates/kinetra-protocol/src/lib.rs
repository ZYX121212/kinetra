//! Bounded, versioned DTOs and framing for Kinetra's private worker and public
//! Agent edges.
//!
//! Wire values are validated into domain values explicitly. Domain types do
//! not derive or depend on Protobuf serialization.

mod agent;
mod learning;
pub use learning::{
    DanceCandidateInput, DanceCueInput, FetchedLearningReference, LEARNING_SIM_VERSION,
    LearningEvidenceRequest, LearningReferenceReview, LearningResearchRead, LearningResearchSource,
    LearningSimCommand, LearningWireError, MAX_LEARNING_CONTEXT_REPLY_BYTES,
    MAX_LEARNING_EVIDENCE_SLICE_BYTES, MAX_LEARNING_SIM_FRAME_BYTES, SelectedLearningReference,
    decode_learning_sim_command, encode_learning_sim_command, learning_content_digest,
};
mod conversion;
mod discovery;
/// Committed Protobuf message definitions for the public Agent edge schema.
#[allow(clippy::all, clippy::pedantic, missing_docs)]
#[rustfmt::skip]
pub mod agent_wire;
mod deployment_journal;
mod episode_archive;
pub use episode_archive::{
    ArchivePublicationState, ArchivePublishError, ArchivePublishStage,
    CALIBRATION_SOURCE_ARCHIVE_VERSION, COMPACT_CONTEXT_ARCHIVE_VERSION, CONTEXT_ARCHIVE_VERSION,
    CONTEXT_QUERY_ARCHIVE_VERSION, CalibrationSourceArchive, ContextArchive, ContextArchiveError,
    ContextArchiveFreshness, ContextQueryArchive, ContextQueryArchiveError, ContextQueryOutcome,
    EPISODE_ARCHIVE_VERSION, EPISODE_STREAM_VERSION, EpisodeArchive, EpisodeArchiveError,
    EpisodeStreamError, EpisodeStreamRecovery, EpisodeStreamStatus, EpisodeStreamWriter,
    HandoffCaptureError, LEARNING_CONTEXT_ARCHIVE_VERSION, LearningContextArchive,
    LegacyEpisodeStreamRecovery, MAX_CONTEXT_ARCHIVE_BYTES, MAX_CONTEXT_BODY_BYTES,
    MAX_CONTEXT_QUERY_ARCHIVE_BYTES, MAX_EPISODE_ARCHIVE_BYTES, MAX_EPISODE_ARCHIVE_EVENTS,
    MAX_EPISODE_EVENT_BYTES, MAX_EPISODE_STREAM_RECORD_BYTES, MAX_MEMORY_ARCHIVE_BYTES,
    MAX_MEMORY_QUERY_ARCHIVE_BYTES, MAX_TASK_ORIGIN_ARCHIVE_BYTES,
    MAX_VISUAL_EPISODE_ARCHIVE_BYTES, MAX_WORLD_EPISODE_ARCHIVE_BYTES, MEMORY_ARCHIVE_VERSION,
    MEMORY_QUERY_ARCHIVE_VERSION, MemoryArchive, MemoryArchiveError, MemoryQueryArchive,
    MemoryQueryArchiveError, MemoryQueryOutcome, TASK_ORIGIN_ARCHIVE_VERSION, TaskOriginArchive,
    TaskOriginError, VISUAL_EPISODE_ARCHIVE_VERSION, VisualEpisodeArchive,
    WORLD_EPISODE_ARCHIVE_VERSION, WorldEpisodeArchive, WorldSourceArchive,
};
/// Committed Protobuf definitions for the independent offline Episode artifact.
#[allow(clippy::all, clippy::pedantic, missing_docs)]
#[rustfmt::skip]
pub mod episode_wire;

/// SHA-256 of the independently versioned offline Episode v1 schema bytes.
pub const EPISODE_V1_SCHEMA_SHA256: [u8; 32] = [
    209, 108, 178, 111, 128, 48, 4, 134, 27, 105, 59, 160, 230, 164, 117, 203, 147, 209, 166, 64,
    253, 228, 192, 44, 72, 141, 45, 143, 40, 56, 241, 95,
];
mod deployment_stream;
pub use deployment_stream::{
    DEPLOYMENT_STREAM_VERSION, DeploymentStreamError, DeploymentStreamRecovery,
    DeploymentStreamStatus, DeploymentStreamWriter, MAX_DEPLOYMENT_STREAM_RECORD_BYTES,
};
mod evidence;
mod evidence_enum;
mod framing;
mod gripper_evidence;
mod gripper_invocation;
mod header;
mod model_deployment;
mod world_invocation;
pub use deployment_journal::{
    DEPLOYMENT_JOURNAL_VERSION, DeploymentJournalError, MAX_DEPLOYMENT_JOURNAL_BYTES,
    MAX_DEPLOYMENT_JOURNAL_RECEIPTS, ModelDeploymentJournal,
};
mod model_state_transport;
mod vision_evidence;
pub use vision_evidence::{
    MAX_VISUAL_ATTEMPT_BYTES, MAX_VISUAL_INPUT_CAPTURE_BYTES, MAX_VISUAL_MODEL_OUTPUT_BYTES,
    MAX_VISUAL_REPLAY_TRUST_BYTES, VISUAL_REPLAY_TRUST_VERSION, VisualAttemptArchive,
    VisualAttemptError, VisualAttemptOutcome, VisualAttemptRejection, VisualAttemptSpec,
    VisualInputCaptureArchive, VisualInputCaptureError, VisualModelOutputArchive,
    VisualModelOutputArchiveError, VisualReplayTrustData, VisualReplayTrustError,
    decode_visual_replay_trust, encode_visual_replay_trust, read_visual_replay_trust,
    write_visual_replay_trust,
};

/// Committed Protobuf definitions for the independently versioned deployment log.
#[allow(clippy::all, clippy::pedantic, missing_docs)]
#[rustfmt::skip]
pub mod deployment_wire;

pub use model_deployment::{decode_model_deployment_receipt, encode_model_deployment_receipt};

/// SHA-256 of the independent deployment artifact v1 schema bytes.
pub const DEPLOYMENT_V1_SCHEMA_SHA256: [u8; 32] = [
    0x7c, 0x3f, 0xb1, 0x04, 0xd5, 0x88, 0x39, 0x31, 0xb5, 0x75, 0x60, 0xc9, 0x7c, 0x99, 0xda, 0x9d,
    0xb6, 0xa8, 0x5d, 0x54, 0xb5, 0x71, 0x95, 0x77, 0x31, 0xc7, 0x33, 0x9a, 0xde, 0xf1, 0xd8, 0x6a,
];

/// Committed Protobuf message definitions for protocol version 1.
#[allow(clippy::all, clippy::pedantic, missing_docs)]
#[rustfmt::skip]
pub mod wire;

pub use agent::{
    AGENT_CONTEXT_QUERY_VERSION, AGENT_MEMORY_QUERY_VERSION, AGENT_TASK_DECLARATION_VERSION,
    AgentCapabilityDescriptor, AgentCapabilityRequest, AgentCapabilitySnapshot,
    AgentContextQueryRejected, AgentContextQueryRequest, AgentContextQueryResponse,
    AgentContextRejectionCode, AgentContextWireError, AgentInvocationAccepted,
    AgentInvocationArguments, AgentInvocationPhase, AgentInvocationProgress,
    AgentInvocationReceipt, AgentInvocationRejected, AgentInvocationRequest,
    AgentMemoryQueryRejected, AgentMemoryQueryRequest, AgentMemoryQueryResponse,
    AgentMemoryReadCompletion, AgentMemoryReadHealth, AgentMemoryRejectionCode,
    AgentMemoryWireError, AgentProtocolError, AgentRejectionCode, AgentSessionAccepted,
    AgentSessionHeartbeat, AgentSessionOpen, AgentSessionRejected, AgentSkillArguments,
    AgentTaskError, AgentWorldMotionProfile, MAX_AGENT_CONTEXT_QUERY_BYTES,
    MAX_AGENT_MEMORY_QUERY_BYTES, MAX_AGENT_MEMORY_READS, MAX_AGENT_NONCE_BYTES,
    MAX_AGENT_TASK_DECLARATION_BYTES, MIN_AGENT_NONCE_BYTES, decode_agent_capability_request,
    decode_agent_capability_snapshot, decode_agent_context_query, decode_agent_context_rejected,
    decode_agent_context_response, decode_agent_invocation, decode_agent_invocation_accepted,
    decode_agent_invocation_progress, decode_agent_invocation_receipt,
    decode_agent_invocation_rejected, decode_agent_memory_query, decode_agent_memory_rejected,
    decode_agent_memory_response, decode_agent_session_accepted, decode_agent_session_heartbeat,
    decode_agent_session_open, decode_agent_session_rejected, decode_agent_task_declaration,
    encode_agent_capability_request, encode_agent_capability_snapshot, encode_agent_context_query,
    encode_agent_context_rejected, encode_agent_context_response, encode_agent_invocation,
    encode_agent_invocation_accepted, encode_agent_invocation_progress,
    encode_agent_invocation_receipt, encode_agent_invocation_rejected, encode_agent_memory_query,
    encode_agent_memory_rejected, encode_agent_memory_response, encode_agent_session_accepted,
    encode_agent_session_heartbeat, encode_agent_session_open, encode_agent_session_rejected,
    encode_agent_task_declaration,
};
pub use conversion::{
    CapabilityDigest, CapabilityManifest, CapabilityManifestError, CapabilityManifestSnapshot,
    HandshakeManifest, MAX_CAPABILITY_MANIFEST_CAPABILITIES, MAX_CAPABILITY_MANIFEST_REQUIREMENTS,
    MAX_CAPABILITY_MANIFEST_SKILLS, ManifestError,
};
pub use discovery::{DiscoveryError, decode_discovery_snapshot, encode_discovery_snapshot};
pub use evidence::{
    EvidenceError, VerifiedMotionEvidence, VerifiedMotionReceipt, decode_execution_event,
    decode_terminal_receipt, decode_verified_motion_receipt, encode_execution_event,
    encode_terminal_receipt, encode_verified_motion_receipt,
};
pub use framing::{FrameIoError, FrameReader, FrameWriter, ReceivedFrame, decode_body};
pub use gripper_evidence::{
    GripperBoundStatus, GripperMismatchEvidence, VerifiedGripperEvidence, VerifiedGripperReceipt,
    decode_verified_gripper_receipt, encode_verified_gripper_receipt,
};
pub use gripper_invocation::{
    GripperInvocationError, GripperInvocationRequest, MAX_GRIPPER_DURATION_NANOS,
    MIN_GRIPPER_DURATION_NANOS, decode_gripper_invocation, encode_gripper_invocation,
};
pub use header::{
    FrameContext, HEADER_LEN, Header, HeaderError, MAX_BODY_LEN, MessageKind, PROTOCOL_MAJOR,
    PROTOCOL_MINOR, ProtocolSequence,
};
pub use model_state_transport::{
    ModelStateWireError, decode_model_state_inference_request, decode_model_state_inference_result,
    decode_model_state_transport_input, encode_model_state_inference_request,
    encode_model_state_inference_result, encode_model_state_transport_input,
};
pub use world_invocation::{
    MAX_WORLD_DURATION_NANOS, MAX_WORLD_INVOCATION_BYTES, MIN_WORLD_DURATION_NANOS,
    WorldInvocationError, WorldMoveToInvocationRequest, decode_world_invocation,
    decode_world_invocation_body, encode_world_invocation,
};

/// SHA-256 of the reviewed `control.proto` bytes committed with private protocol 1.41.
pub const CONTROL_V1_SCHEMA_SHA256: [u8; 32] = [
    0x4a, 0xc9, 0xe1, 0x9b, 0xaf, 0x67, 0xc6, 0xf7, 0xbc, 0x56, 0xe9, 0xc0, 0x25, 0x7f, 0x4d, 0x55,
    0xda, 0x54, 0x25, 0x99, 0x96, 0xc5, 0xe0, 0xce, 0xd7, 0x9f, 0x7b, 0x4b, 0x4c, 0xd9, 0xd2, 0x5f,
];

/// SHA-256 of the separately versioned public Agent edge schema.
pub const AGENT_V1_SCHEMA_SHA256: [u8; 32] = [
    0xe6, 0x4e, 0x94, 0x27, 0xde, 0x7a, 0x82, 0x2a, 0x1e, 0x76, 0xe6, 0xf3, 0x0e, 0x50, 0x93, 0x56,
    0x56, 0xa3, 0x88, 0x39, 0xed, 0xe1, 0x41, 0x45, 0x44, 0x80, 0x40, 0xeb, 0x1a, 0xda, 0x15, 0x68,
];

mod world_preparation;
pub use world_preparation::{
    MAX_WORLD_SESSION_PREPARATION_BYTES, WORLD_SESSION_PREPARATION_VERSION,
    WorldSessionPreparation, WorldSessionPreparationError, WorldSessionPreparationSpec,
};

mod task_progress_archive;
pub use task_progress_archive::{
    MAX_TASK_PROGRESS_ARCHIVE_BYTES, MAX_TASK_PROGRESS_CHILDREN, TASK_PROGRESS_ARCHIVE_MAGIC,
    TASK_PROGRESS_ARCHIVE_VERSION, TaskProgressArchive, TaskProgressArchiveError,
};

mod task_transition_archive;
pub use task_transition_archive::{
    MAX_TASK_TRANSITION_ARCHIVE_BYTES, MAX_TASK_TRANSITION_RECORD_BYTES,
    MAX_TASK_TRANSITION_RECORDS, TASK_TRANSITION_ARCHIVE_VERSION, TaskTransitionArchive,
    TaskTransitionArchiveError,
};

mod task_command_record;
pub use task_command_record::{
    MAX_TASK_COMMAND_INPUTS, MAX_TASK_COMMAND_RECORD_BYTES, MAX_TASK_COMMAND_RECORDS,
    TaskCommandEvent, TaskCommandReason, TaskCommandRecord, TaskCommandRecordError,
    TaskCommandScope,
};

mod task_command_history;
pub use task_command_history::{TaskCommandExtent, TaskCommandHistory, TaskCommandHistoryError};

mod task_command_close;
pub use task_command_close::{
    TaskCommandCloseError, TaskCommandCloseRecord, TaskCommandIngressEnd,
    TaskCommandIngressEndReason,
};

mod task_session_close;
pub use task_session_close::{TaskSessionCloseError, TaskSessionCloseRecord};

pub use episode_archive::{
    KNOWLEDGE_ARCHIVE_MAGIC, KNOWLEDGE_ARCHIVE_VERSION, KnowledgeArchiveError,
    KnowledgeSourceArchive, MAX_KNOWLEDGE_ARCHIVE_BYTES,
};

pub use episode_archive::{OBSERVED_GOAL_TASK_ORIGIN_VERSION, TaskGoalEvidencePolicy};

mod task_goal_observation;
pub use task_goal_observation::{
    MAX_TASK_GOAL_OBSERVATION_BYTES, TaskGoalObservationArchive, TaskGoalObservationArchiveError,
};
