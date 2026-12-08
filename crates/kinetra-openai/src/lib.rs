//! External `OpenAI` Responses adapter for non-control threads only.
//!
//! This crate has no device, actuator, permission or execution implementation.
//! Tool calls are untrusted proposals: callers must use the public Agent SDK and
//! trusted local admission, state freshness and safety checks before any action.
//! Blocking HTTP must never run on a control or async-executor thread.
mod binding;
mod brain;
mod brain_record;
mod brain_record_history;
mod brain_record_tools;
pub use brain_record_history::{BrainClosedEvidence, BrainClosedHistory};
mod brain_record_close;
pub use brain_record_close::{BrainJournalClose, BrainJournalEnd, BrainJournalTail};
mod brain_record_binding;
mod brain_record_budget;
mod brain_record_continuation;
pub use brain_record_continuation::{BrainContinuationHistory, BrainContinuationTurn};
mod brain_record_call;
pub use brain_record_budget::{BrainBudgetHistory, BrainBudgetTurn};
mod brain_record_store;
pub use brain_record::{BrainCallJournal, BrainRecordError, BrainRecordKind, BrainRecordScope};
pub use brain_record_binding::BrainActionBinding;
pub use brain_record_store::{BrainRecord, MAX_BRAIN_RECORD_BYTES};
mod client;
mod config;
mod conversation;
mod error;
mod json;
mod research;
mod tools;
pub use research::{
    MAX_RESEARCH_DOCUMENT_BYTES, MAX_RESEARCH_DOCUMENT_SLICE_BYTES, ReadOnlyResearch,
    ResearchCapabilities, ResearchDiagnostics, ResearchDocument, ResearchDocumentError,
    ResearchDocumentFetchFailure, ResearchDocumentHandle, ResearchDocumentMetadata,
    ResearchDocumentSlice, ResearchError, ResearchFailure, ResearchFailureKind,
    ResearchRecoveryGuidance, ResearchRecoveryStrategy, ResearchReferenceReview,
    ResearchReferenceSelection, ResearchRejectedDocument, ResearchSourceScope, ResearchStage,
};

pub use binding::WorldInvocationScope;
pub use brain::{BrainClient, BrainConfig, BrainConversation, BrainProvider};
pub use client::OpenAiClient;
pub use config::{ApiKey, MODEL_SNAPSHOT};
pub use conversation::{Conversation, ModelTurn, ModelUsage};
pub use error::OpenAiError;
pub use tools::{AllowedTools, StateQuery, ToolArguments, ToolCall, ToolKind};

/// Maximum serialized input or continuation size, in bytes.
pub const MAX_CONTEXT_BYTES: usize = 65_536;
/// Maximum response body size, before JSON parsing, in bytes.
pub const MAX_RESPONSE_BYTES: usize = 131_072;
/// Maximum completed HTTP attempts in one conversation, including failures.
pub const MAX_MODEL_ATTEMPTS: usize = 24;
/// Maximum reported cumulative token usage in one conversation.
pub const MAX_TOTAL_TOKENS: u64 = 100_000;
/// Maximum provider-reported input tokens accepted for one response.
/// This is distinct from the conservative byte admission reservation and is not a tokenizer.
pub const MAX_INPUT_TOKENS: u64 = 8_000;
/// Maximum output tokens requested per response.
pub const MAX_OUTPUT_TOKENS: u64 = 2_000;

mod memory_feedback;
pub use memory_feedback::{MemoryFeedbackError, memory_tool_feedback};

mod context_feedback;
pub use context_feedback::{ContextFeedbackError, context_tool_feedback, original_context_packet};

mod learning_memory_feedback;
pub use learning_memory_feedback::{LearningMemoryBinding, LearningMemoryFeedbackError};

mod learning_memory_history;

mod learning_context_delivery;
mod learning_context_feedback;
mod learning_context_history;
mod learning_context_refusal;
pub use learning_context_delivery::learning_context_delivery_refusal_feedback;
pub use learning_context_feedback::{
    LearningContextFeedbackError, LearningEvidenceSelection, MAX_LEARNING_EVIDENCE_BYTES,
    learning_context_decision_feedback, learning_context_declaration,
    learning_context_evidence_feedback, learning_context_evidence_result_feedback,
    learning_context_tool_feedback,
};
pub use learning_context_refusal::learning_context_result_feedback;

pub use learning_context_history::LearningEvidenceConsumption;

mod learning_research_feedback;
pub use learning_research_feedback::{
    LearningResearchReadError, LearningResearchReadRefusal, learning_research_document_feedback,
    learning_research_document_refusal,
};

mod learning_research_history;
pub use learning_research_history::{
    LearningResearchReadConsumption, LearningResearchReadEvidence,
};

mod learning_reference_history;
pub use learning_reference_history::{
    LearningReferenceSelectionConsumption, LearningReferenceSelectionEvidence,
};

#[cfg(test)]
mod learning_complete_delivery_tests;
