//! Source-linked historical State representation on non-control model threads.
use crate::{BrainRecord, BrainRecordError, MAX_CONTEXT_BYTES, OpenAiError};
use runifold::model::{ContentPart, Message, Role};
use serde_json::{Value, json};
const KEY: &str = "kinetra_state_window";
#[path = "brain_context_window.rs"]
mod context_window;
#[path = "brain_learning_window.rs"]
mod learning_window;
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum HistoryMode {
    Standard,
    LearningContext,
    LearningContextCompact,
    LearningFeedbackCompact,
    LearningEvidence,
    LearningEvidenceDictionary,
    LearningEvidenceStream,
    LearningEvidenceNotes,
    LearningEvidenceOffers,
    LearningEvidenceThin,
    LearningEvidenceRecovery,
    LearningEvidenceRequired,
    LearningEvidenceProgress,
    LearningEvidenceReadView,
    LearningEvidenceContextLedger,
    LearningEvidenceSourceStage,
    LearningEvidenceToolPurpose,
    LearningEvidenceDecisionState,
    LearningEvidenceCompactDecisionState,
    LearningEvidenceQueryContract,
    LearningEvidenceSharedMetadata,
    LearningResearchWindow,
    LearningNativeSelections,
    LearningRetainedReference,
    LearningReviewedSources,
    LearningDocumentProgress,
    LearningReviewArguments,
    LearningResearchDecision,
    LearningSearchScope,
    LearningLiteralSource,
    LearningReadBudget,
    LearningSourceHandles,
    LearningStrictTools,
    LearningResearchChoice,
    LearningReviewDuplicates,
    LearningReviewCorrection,
    LearningCandidateBudget,
    LearningCandidateMaterial,
    LearningReferenceAlternatives,
    LearningReferenceRole,
    LearningSearchOutcome,
    LearningCandidateReference,
    LearningEvidencePairs,
    LearningSearchBalance,
}
impl HistoryMode {
    pub(crate) const fn requires_native_tool(self) -> bool {
        matches!(
            self,
            Self::LearningEvidenceRequired
                | Self::LearningEvidenceProgress
                | Self::LearningEvidenceReadView
                | Self::LearningEvidenceContextLedger
                | Self::LearningEvidenceSourceStage
                | Self::LearningEvidenceToolPurpose
                | Self::LearningEvidenceDecisionState
                | Self::LearningEvidenceCompactDecisionState
                | Self::LearningEvidenceQueryContract
                | Self::LearningEvidenceSharedMetadata
                | Self::LearningResearchWindow
                | Self::LearningNativeSelections
                | Self::LearningRetainedReference
                | Self::LearningReviewedSources
                | Self::LearningDocumentProgress
                | Self::LearningReviewArguments
                | Self::LearningReviewCorrection
                | Self::LearningCandidateBudget
                | Self::LearningCandidateMaterial
                | Self::LearningReferenceAlternatives
                | Self::LearningReferenceRole
                | Self::LearningSearchOutcome
                | Self::LearningCandidateReference
                | Self::LearningEvidencePairs
                | Self::LearningSearchBalance
                | Self::LearningReviewDuplicates
                | Self::LearningResearchChoice
                | Self::LearningStrictTools
                | Self::LearningSourceHandles
                | Self::LearningReadBudget
                | Self::LearningLiteralSource
                | Self::LearningSearchScope
                | Self::LearningResearchDecision
        )
    }
    pub(crate) const fn has_current_offer(self) -> bool {
        matches!(
            self,
            Self::LearningEvidenceOffers
                | Self::LearningEvidenceThin
                | Self::LearningEvidenceRecovery
                | Self::LearningEvidenceRequired
                | Self::LearningEvidenceProgress
                | Self::LearningEvidenceReadView
                | Self::LearningEvidenceContextLedger
                | Self::LearningEvidenceSourceStage
                | Self::LearningEvidenceToolPurpose
                | Self::LearningEvidenceQueryContract
                | Self::LearningEvidenceSharedMetadata
                | Self::LearningResearchWindow
                | Self::LearningNativeSelections
                | Self::LearningRetainedReference
                | Self::LearningReviewedSources
                | Self::LearningDocumentProgress
                | Self::LearningReviewArguments
                | Self::LearningResearchDecision
                | Self::LearningSearchScope
                | Self::LearningLiteralSource
                | Self::LearningReviewCorrection
                | Self::LearningCandidateBudget
                | Self::LearningCandidateMaterial
                | Self::LearningReferenceAlternatives
                | Self::LearningReferenceRole
                | Self::LearningSearchOutcome
                | Self::LearningCandidateReference
                | Self::LearningEvidencePairs
                | Self::LearningSearchBalance
                | Self::LearningReviewDuplicates
                | Self::LearningResearchChoice
                | Self::LearningStrictTools
                | Self::LearningSourceHandles
                | Self::LearningReadBudget
        )
    }
    pub(crate) const fn is_learning(self) -> bool {
        !matches!(self, Self::Standard)
    }
    pub(crate) const fn capacity(self) -> usize {
        match self {
            Self::Standard => MAX_CONTEXT_BYTES,
            Self::LearningContext
            | Self::LearningContextCompact
            | Self::LearningFeedbackCompact
            | Self::LearningEvidence
            | Self::LearningEvidenceDictionary
            | Self::LearningEvidenceStream
            | Self::LearningEvidenceNotes
            | Self::LearningEvidenceOffers
            | Self::LearningEvidenceThin
            | Self::LearningEvidenceRecovery
            | Self::LearningEvidenceRequired
            | Self::LearningEvidenceProgress
            | Self::LearningEvidenceReadView
            | Self::LearningEvidenceContextLedger
            | Self::LearningEvidenceSourceStage
            | Self::LearningEvidenceToolPurpose
            | Self::LearningEvidenceDecisionState
            | Self::LearningEvidenceCompactDecisionState
            | Self::LearningEvidenceQueryContract
            | Self::LearningEvidenceSharedMetadata
            | Self::LearningResearchWindow
            | Self::LearningNativeSelections
            | Self::LearningRetainedReference
            | Self::LearningReviewedSources
            | Self::LearningDocumentProgress
            | Self::LearningReviewArguments
            | Self::LearningResearchDecision
            | Self::LearningReviewCorrection
            | Self::LearningCandidateBudget
            | Self::LearningCandidateMaterial
            | Self::LearningReferenceAlternatives
            | Self::LearningReferenceRole
            | Self::LearningSearchOutcome
            | Self::LearningCandidateReference
            | Self::LearningEvidencePairs
            | Self::LearningSearchBalance
            | Self::LearningReviewDuplicates
            | Self::LearningResearchChoice
            | Self::LearningStrictTools
            | Self::LearningSourceHandles
            | Self::LearningReadBudget
            | Self::LearningLiteralSource
            | Self::LearningSearchScope => MAX_CONTEXT_BYTES * (2 * crate::MAX_MODEL_ATTEMPTS + 2),
        }
    }
    pub(crate) fn attach(
        self,
        request: &mut runifold::model::ModelRequest,
        messages: &[Message],
    ) -> Result<(), OpenAiError> {
        if self == Self::Standard {
            return attach(request, messages);
        }
        let (projected, manifest) = if self == Self::LearningSearchOutcome {
            search_outcome::history(messages)?
        } else if self == Self::LearningReferenceRole {
            reference_role::history(messages)?
        } else if self == Self::LearningReferenceAlternatives {
            reference_alternatives::history(messages)?
        } else if self == Self::LearningCandidateMaterial {
            candidate_material::history(messages)?
        } else if self == Self::LearningCandidateBudget {
            candidate_budget::history(messages)?
        } else if self == Self::LearningReviewCorrection {
            review_correction::history(messages)?
        } else if self == Self::LearningCandidateReference {
            candidate_reference::history(messages)?
        } else if self == Self::LearningEvidencePairs {
            evidence_pairs::history(messages)?
        } else if self == Self::LearningSearchBalance {
            search_balance::history(messages)?
        } else if self == Self::LearningReviewDuplicates {
            review_duplicates::history(messages)?
        } else if self == Self::LearningResearchChoice {
            research_choice::history(messages)?
        } else if self == Self::LearningStrictTools {
            strict_tools::history(messages)?
        } else if self == Self::LearningSourceHandles {
            source_handles::history(messages)?
        } else if self == Self::LearningReadBudget {
            read_budget::history(messages)?
        } else if self == Self::LearningLiteralSource {
            literal_source::history(messages)?
        } else if self == Self::LearningSearchScope {
            search_scope::history(messages)?
        } else if self == Self::LearningResearchDecision {
            research_decision::history(messages)?
        } else if self == Self::LearningReviewArguments {
            review_arguments::history(messages)?
        } else if self == Self::LearningDocumentProgress {
            document_progress::history(messages)?
        } else if self == Self::LearningReviewedSources {
            reviewed_sources::history(messages)?
        } else if self == Self::LearningRetainedReference {
            retained_reference::history(messages)?
        } else if self == Self::LearningNativeSelections {
            native_selections::history(messages)?
        } else if self == Self::LearningResearchWindow {
            research_window::history(messages)?
        } else if self == Self::LearningEvidenceSharedMetadata {
            shared_metadata::history(messages)?
        } else if self == Self::LearningEvidenceQueryContract {
            query_contract::history(messages)?
        } else if self == Self::LearningEvidenceCompactDecisionState {
            compact_decision_state::history(messages)?
        } else if self == Self::LearningEvidenceDecisionState {
            decision_state::history(messages)?
        } else if self == Self::LearningEvidenceToolPurpose {
            tool_purpose::history(messages)?
        } else if self == Self::LearningEvidenceSourceStage {
            offer_view::history(messages)?
        } else if self == Self::LearningEvidenceContextLedger {
            context_ledger::history(messages)?
        } else if self == Self::LearningEvidenceReadView {
            learning_window::evidence_read_view_project(messages)?
        } else if self == Self::LearningEvidenceProgress {
            learning_window::evidence_progress_project(messages)?
        } else if self == Self::LearningEvidenceRequired {
            let (messages, mut manifest) = proposal_recovery::history(messages)?;
            manifest["profile"] = learning_evidence_required_profile();
            (messages, manifest)
        } else if self == Self::LearningEvidenceRecovery {
            proposal_recovery::history(messages)?
        } else if self == Self::LearningEvidenceThin {
            thin_decision::history(messages)?
        } else if self == Self::LearningEvidenceOffers {
            current_offer::history(messages)?
        } else if self == Self::LearningEvidenceNotes {
            learning_window::evidence_notes_project(messages)?
        } else if self == Self::LearningEvidenceStream {
            learning_window::evidence_stream_project(messages)?
        } else if self == Self::LearningEvidenceDictionary {
            learning_window::evidence_dictionary_project(messages)?
        } else if self == Self::LearningEvidence {
            learning_window::evidence_project(messages)?
        } else if self == Self::LearningFeedbackCompact {
            learning_window::feedback_project(messages)?
        } else if self == Self::LearningContextCompact {
            learning_window::compact_project(messages)?
        } else {
            learning_window::project(messages)?
        };
        request.messages = projected;
        request.metadata.insert(KEY.into(), manifest);
        Ok(())
    }
}
pub(crate) fn learning_profile() -> Value {
    json!({"version":6,"method":"superseded-source-complete-learning-context-v1","maximum_history_bytes":HistoryMode::LearningContext.capacity()})
}
pub(crate) fn learning_compact_profile() -> Value {
    json!({"version":7,"method":"lossless-source-complete-learning-context-v2","maximum_history_bytes":HistoryMode::LearningContextCompact.capacity()})
}

pub(crate) fn learning_feedback_profile() -> Value {
    json!({"version":8,"method":"lossless-source-complete-learning-feedback-v1","maximum_history_bytes":HistoryMode::LearningFeedbackCompact.capacity()})
}

pub(crate) fn learning_evidence_profile() -> Value {
    json!({"version":9,"method":"decision-and-charged-evidence-learning-v1","maximum_history_bytes":HistoryMode::LearningEvidence.capacity()})
}

pub(crate) fn learning_evidence_dictionary_profile() -> Value {
    json!({"version":10,"method":"decision-and-charged-evidence-dictionaries-v1","maximum_history_bytes":HistoryMode::LearningEvidenceDictionary.capacity()})
}

pub(crate) fn learning_evidence_stream_profile() -> Value {
    json!({"version":11,"method":"consumed-evidence-ledger-and-source-references-v1","maximum_history_bytes":HistoryMode::LearningEvidenceStream.capacity()})
}

pub(crate) fn learning_evidence_notes_profile() -> Value {
    json!({"version":12,"method":"explicit-bounded-reading-notes-and-original-memory-outcomes-v1","maximum_history_bytes":HistoryMode::LearningEvidenceNotes.capacity()})
}

pub(crate) fn learning_evidence_offers_profile() -> Value {
    json!({"version":13,"method":"current-request-offer-and-historical-correction-scope-v1","maximum_history_bytes":HistoryMode::LearningEvidenceOffers.capacity()})
}

pub(crate) fn learning_evidence_thin_profile() -> Value {
    json!({"version":14,"method":"selected-decision-state-with-original-observation-lineage-v1","maximum_history_bytes":HistoryMode::LearningEvidenceThin.capacity()})
}

pub(crate) fn learning_evidence_recovery_profile() -> Value {
    json!({"version":15,"method":"status-preserving-historical-proposal-corrections-v1","maximum_history_bytes":HistoryMode::LearningEvidenceRecovery.capacity()})
}

pub(crate) fn learning_evidence_required_profile() -> Value {
    json!({"version":16,"method":"required-native-tool-with-status-preserving-corrections-v1","maximum_history_bytes":HistoryMode::LearningEvidenceRequired.capacity()})
}

pub(crate) fn learning_evidence_progress_profile() -> Value {
    json!({"version":17,"method":"recorded-reference-byte-progress-without-understanding-or-authority-v1","maximum_history_bytes":HistoryMode::LearningEvidenceProgress.capacity()})
}
pub(crate) fn learning_evidence_read_view_profile() -> Value {
    json!({"version":18,"method":"compact-charged-reference-read-and-next-uncovered-byte-v1","maximum_history_bytes":HistoryMode::LearningEvidenceReadView.capacity()})
}
pub(crate) fn learning_evidence_context_ledger_profile() -> Value {
    json!({"version":19,"method":"superseded-context-reference-table-with-exact-current-evidence-v1","maximum_history_bytes":HistoryMode::LearningEvidenceContextLedger.capacity()})
}
pub(crate) fn learning_evidence_source_stage_profile() -> Value {
    json!({"version":20,"method":"compact-current-offer-with-recorded-source-kind-stage-v1","maximum_history_bytes":HistoryMode::LearningEvidenceSourceStage.capacity()})
}
pub(crate) fn learning_evidence_tool_purpose_profile() -> Value {
    json!({"version":21,"method":"recorded-source-purpose-in-current-tool-descriptions-v1","maximum_history_bytes":HistoryMode::LearningEvidenceToolPurpose.capacity()})
}
pub(crate) fn learning_evidence_decision_state_profile() -> Value {
    json!({"version":22,"method":"bounded-exact-active-decision-data-with-full-original-journal-v1","maximum_history_bytes":HistoryMode::LearningEvidenceDecisionState.capacity()})
}
pub(crate) fn learning_evidence_compact_decision_state_profile() -> Value {
    json!({"version":23,"method":"reversible-compact-active-decision-data-with-full-original-journal-v1","maximum_history_bytes":HistoryMode::LearningEvidenceCompactDecisionState.capacity()})
}
pub(crate) fn learning_evidence_shared_metadata_profile() -> Value {
    json!({"version":25,"method":"exact-shared-literal-metadata-v1","maximum_history_bytes":HistoryMode::LearningEvidenceSharedMetadata.capacity()})
}
pub(crate) fn learning_evidence_query_contract_profile() -> Value {
    json!({"version":24,"method":"configured-query-contract-in-current-tools-v1","maximum_history_bytes":HistoryMode::LearningEvidenceQueryContract.capacity()})
}
pub(crate) fn shared_metadata_contains(messages: &[Message], expected: &Message) -> bool {
    shared_metadata::contains(messages, expected)
}
#[cfg(test)]
pub(crate) fn expanded_shared_frame(value: &Value) -> Result<Value, OpenAiError> {
    shared_metadata::expand_frame(value)
}
pub(crate) fn compact_decision_state_contains(messages: &[Message], expected: &Message) -> bool {
    compact_decision_state::contains(messages, expected)
}
pub(crate) fn decision_state_contains(messages: &[Message], expected: &Message) -> bool {
    decision_state::contains(messages, expected)
}
pub(crate) fn requires_tool(root: &BrainRecord) -> bool {
    root.payload()["message_window_profile"] == learning_evidence_required_profile()
        || root.payload()["message_window_profile"] == learning_evidence_progress_profile()
        || root.payload()["message_window_profile"] == learning_evidence_read_view_profile()
        || root.payload()["message_window_profile"] == learning_evidence_context_ledger_profile()
        || root.payload()["message_window_profile"] == learning_evidence_source_stage_profile()
        || root.payload()["message_window_profile"] == learning_evidence_tool_purpose_profile()
        || root.payload()["message_window_profile"] == learning_evidence_decision_state_profile()
        || root.payload()["message_window_profile"]
            == learning_evidence_compact_decision_state_profile()
        || root.payload()["message_window_profile"] == learning_evidence_query_contract_profile()
        || root.payload()["message_window_profile"] == learning_evidence_shared_metadata_profile()
        || root.payload()["message_window_profile"] == learning_evidence_research_window_profile()
        || root.payload()["message_window_profile"] == learning_native_selections_profile()
        || root.payload()["message_window_profile"] == learning_retained_reference_profile()
        || root.payload()["message_window_profile"] == learning_reviewed_sources_profile()
        || root.payload()["message_window_profile"] == learning_document_progress_profile()
        || root.payload()["message_window_profile"] == learning_review_arguments_profile()
        || root.payload()["message_window_profile"] == learning_review_correction_profile()
        || root.payload()["message_window_profile"] == learning_candidate_budget_profile()
        || root.payload()["message_window_profile"] == learning_candidate_material_profile()
        || root.payload()["message_window_profile"] == learning_reference_alternatives_profile()
        || root.payload()["message_window_profile"] == learning_reference_role_profile()
        || root.payload()["message_window_profile"] == learning_search_outcome_profile()
        || root.payload()["message_window_profile"] == learning_candidate_reference_profile()
        || root.payload()["message_window_profile"] == learning_evidence_pairs_profile()
        || root.payload()["message_window_profile"] == learning_search_balance_profile()
        || root.payload()["message_window_profile"] == learning_review_duplicates_profile()
        || root.payload()["message_window_profile"] == learning_research_choice_profile()
        || root.payload()["message_window_profile"] == learning_strict_tools_profile()
        || root.payload()["message_window_profile"] == learning_source_handles_profile()
        || root.payload()["message_window_profile"] == learning_read_budget_profile()
        || root.payload()["message_window_profile"] == learning_literal_source_profile()
        || root.payload()["message_window_profile"] == learning_search_scope_profile()
        || root.payload()["message_window_profile"] == learning_research_decision_profile()
}

pub(crate) fn profile() -> Value {
    json!({"version":5,"method":"source-linked-context-after-fresh-state-v5"})
}
fn linked_profile() -> Value {
    json!({"version":4,"method":"consumed-state-context-linked-memory-v4"})
}
fn table_profile() -> Value {
    json!({"version":3,"method":"consumed-superseded-state-v3"})
}
fn compact_profile() -> Value {
    json!({"version":2,"method":"consumed-superseded-state-v2"})
}
fn legacy_profile() -> Value {
    json!({"version":1,"method":"consumed-superseded-state-v1"})
}
#[derive(Clone, Copy)]
enum Projection {
    Original,
    Compact,
    Table,
    ContextLinked,
    ContextRetired,
}
fn reference_review_only_profile(root: &BrainRecord) -> bool {
    root.payload()["message_window_profile"] == learning_reviewed_sources_profile()
        || root.payload()["message_window_profile"] == learning_document_progress_profile()
        || root.payload()["message_window_profile"] == learning_review_arguments_profile()
        || root.payload()["message_window_profile"] == learning_review_correction_profile()
        || root.payload()["message_window_profile"] == learning_candidate_budget_profile()
        || root.payload()["message_window_profile"] == learning_candidate_material_profile()
        || root.payload()["message_window_profile"] == learning_reference_alternatives_profile()
        || root.payload()["message_window_profile"] == learning_reference_role_profile()
        || root.payload()["message_window_profile"] == learning_search_outcome_profile()
        || root.payload()["message_window_profile"] == learning_candidate_reference_profile()
        || root.payload()["message_window_profile"] == learning_evidence_pairs_profile()
        || root.payload()["message_window_profile"] == learning_search_balance_profile()
        || root.payload()["message_window_profile"] == learning_review_duplicates_profile()
        || root.payload()["message_window_profile"] == learning_research_choice_profile()
        || root.payload()["message_window_profile"] == learning_strict_tools_profile()
        || root.payload()["message_window_profile"] == learning_source_handles_profile()
        || root.payload()["message_window_profile"] == learning_read_budget_profile()
        || root.payload()["message_window_profile"] == learning_literal_source_profile()
        || root.payload()["message_window_profile"] == learning_search_scope_profile()
        || root.payload()["message_window_profile"] == learning_research_decision_profile()
}
pub(crate) fn recorded(root: &BrainRecord) -> Result<bool, BrainRecordError> {
    let mode = crate::brain_record::profile::Mode::read(root)?;
    if reference_review_only_profile(root)
        && mode != crate::brain_record::profile::Mode::LearningReferenceReview
    {
        return Err(BrainRecordError::Binding);
    }
    if (root.payload()["message_window_profile"] == learning_evidence_research_window_profile()
        || root.payload()["message_window_profile"] == learning_native_selections_profile()
        || root.payload()["message_window_profile"] == learning_retained_reference_profile()
        || root.payload()["message_window_profile"] == learning_reviewed_sources_profile()
        || root.payload()["message_window_profile"] == learning_document_progress_profile()
        || root.payload()["message_window_profile"] == learning_review_arguments_profile()
        || root.payload()["message_window_profile"] == learning_review_correction_profile()
        || root.payload()["message_window_profile"] == learning_candidate_budget_profile()
        || root.payload()["message_window_profile"] == learning_candidate_material_profile()
        || root.payload()["message_window_profile"] == learning_reference_alternatives_profile()
        || root.payload()["message_window_profile"] == learning_reference_role_profile()
        || root.payload()["message_window_profile"] == learning_search_outcome_profile()
        || root.payload()["message_window_profile"] == learning_candidate_reference_profile()
        || root.payload()["message_window_profile"] == learning_evidence_pairs_profile()
        || root.payload()["message_window_profile"] == learning_search_balance_profile()
        || root.payload()["message_window_profile"] == learning_review_duplicates_profile()
        || root.payload()["message_window_profile"] == learning_research_choice_profile()
        || root.payload()["message_window_profile"] == learning_strict_tools_profile()
        || root.payload()["message_window_profile"] == learning_source_handles_profile()
        || root.payload()["message_window_profile"] == learning_read_budget_profile()
        || root.payload()["message_window_profile"] == learning_literal_source_profile()
        || root.payload()["message_window_profile"] == learning_search_scope_profile()
        || root.payload()["message_window_profile"] == learning_research_decision_profile())
        && !matches!(
            mode,
            crate::brain_record::profile::Mode::LearningResearch
                | crate::brain_record::profile::Mode::LearningReference
                | crate::brain_record::profile::Mode::LearningReferenceReview
        )
    {
        return Err(BrainRecordError::Binding);
    }
    let learning = mode.history().is_learning();
    let evidence = root.payload()["message_window_profile"] == learning_evidence_profile()
        || root.payload()["message_window_profile"] == learning_evidence_dictionary_profile()
        || root.payload()["message_window_profile"] == learning_evidence_stream_profile()
        || root.payload()["message_window_profile"] == learning_evidence_notes_profile()
        || root.payload()["message_window_profile"] == learning_evidence_offers_profile()
        || root.payload()["message_window_profile"] == learning_evidence_thin_profile()
        || root.payload()["message_window_profile"] == learning_evidence_recovery_profile()
        || requires_tool(root);
    if evidence != mode.is_evidence() {
        return Err(BrainRecordError::Binding);
    }
    let compact = root.payload()["message_window_profile"] == learning_compact_profile()
        || root.payload()["message_window_profile"] == learning_feedback_profile();
    if learning
        != (root.payload()["message_window_profile"] == learning_profile() || compact || evidence)
        || (compact && mode != crate::brain_record::profile::Mode::LearningContextRecovery)
    {
        return Err(BrainRecordError::Binding);
    }
    match root.payload().get("message_window_profile") {
        None => Ok(false),
        Some(v) if known_recorded_profile(v) => Ok(true),
        _ => Err(BrainRecordError::Binding),
    }
}
fn known_recorded_profile(v: &Value) -> bool {
    *v == learning_profile()
        || *v == learning_compact_profile()
        || *v == learning_feedback_profile()
        || *v == learning_evidence_profile()
        || *v == learning_evidence_dictionary_profile()
        || *v == learning_evidence_stream_profile()
        || *v == learning_evidence_notes_profile()
        || *v == learning_evidence_offers_profile()
        || *v == learning_evidence_thin_profile()
        || *v == learning_evidence_recovery_profile()
        || *v == learning_evidence_required_profile()
        || *v == learning_evidence_progress_profile()
        || *v == learning_evidence_read_view_profile()
        || *v == learning_evidence_context_ledger_profile()
        || *v == learning_evidence_source_stage_profile()
        || *v == learning_evidence_tool_purpose_profile()
        || *v == learning_evidence_decision_state_profile()
        || *v == learning_evidence_compact_decision_state_profile()
        || *v == learning_evidence_query_contract_profile()
        || *v == learning_evidence_shared_metadata_profile()
        || *v == learning_evidence_research_window_profile()
        || *v == learning_native_selections_profile()
        || *v == learning_retained_reference_profile()
        || *v == learning_reviewed_sources_profile()
        || *v == learning_document_progress_profile()
        || *v == learning_review_arguments_profile()
        || *v == learning_review_correction_profile()
        || *v == learning_candidate_budget_profile()
        || *v == learning_candidate_material_profile()
        || *v == learning_reference_alternatives_profile()
        || *v == learning_reference_role_profile()
        || *v == learning_search_outcome_profile()
        || *v == learning_candidate_reference_profile()
        || *v == learning_evidence_pairs_profile()
        || *v == learning_search_balance_profile()
        || *v == learning_review_duplicates_profile()
        || *v == learning_research_choice_profile()
        || *v == learning_strict_tools_profile()
        || *v == learning_source_handles_profile()
        || *v == learning_read_budget_profile()
        || *v == learning_literal_source_profile()
        || *v == learning_search_scope_profile()
        || *v == learning_research_decision_profile()
        || *v == profile()
        || *v == linked_profile()
        || *v == table_profile()
        || *v == compact_profile()
        || *v == legacy_profile()
}

struct Group<'a> {
    index: usize,
    call: &'a runifold::model::ToolCall,
    result: Value,
    pair: &'a [Message],
}
fn groups(messages: &[Message], text_calls: bool) -> Vec<Group<'_>> {
    if !messages.len().is_multiple_of(2)
        || messages.iter().flat_map(|m| &m.content).any(|p| {
            matches!(
                p,
                ContentPart::ProviderOpaque(_) | ContentPart::Reasoning(_)
            )
        })
        || messages[2..]
            .chunks_exact(2)
            .any(|p| p[0].role != Role::Assistant || p[1].role != Role::Tool)
    {
        return Vec::new();
    }
    messages[2..]
        .chunks_exact(2)
        .enumerate()
        .filter_map(|(index, pair)| {
            let call = if text_calls {
                let mut calls = pair[0].content.iter().filter_map(|part| match part {
                    ContentPart::ToolCall(call) => Some(call),
                    _ => None,
                });
                let call = calls.next()?;
                if calls.next().is_some()
                    || pair[0]
                        .content
                        .iter()
                        .any(|p| !matches!(p, ContentPart::Text { .. } | ContentPart::ToolCall(_)))
                {
                    return None;
                }
                call
            } else {
                let [ContentPart::ToolCall(call)] = pair[0].content.as_slice() else {
                    return None;
                };
                call
            };
            let [ContentPart::ToolResult(result)] = pair[1].content.as_slice() else {
                return None;
            };
            let [ContentPart::Text { text }] = result.content.as_slice() else {
                return None;
            };
            if pair[0].role != Role::Assistant
                || pair[1].role != Role::Tool
                || call.id != result.call_id
                || result.is_error
            {
                return None;
            }
            Some(Group {
                index,
                call,
                result: crate::json::decode(text.as_bytes()).ok()?,
                pair,
            })
        })
        .collect()
}
fn digest(value: &impl serde::Serialize) -> Result<String, OpenAiError> {
    let text = serde_json::to_string(value).map_err(OpenAiError::Json)?;
    if text.len() > MAX_CONTEXT_BYTES {
        return Err(OpenAiError::Capacity);
    }
    Ok(kinetra_protocol::learning_content_digest(&text))
}
fn retired(old: &Group<'_>, new: &Group<'_>, action: &Group<'_>, projection: Projection) -> bool {
    let original = &old.result;
    let later = &new.result;
    let args = &action.call.arguments;
    let names = [
        "context_id",
        "state_version",
        "scene_revision",
        "skill_id",
        "skill_revision",
    ];
    if names
        .iter()
        .any(|k| original.get(k).is_none() || original.get(k) != args.get(k))
    {
        return false;
    }
    let observation = &original["observation"];
    let newer = &later["observation"];
    let domains = ["clock_id", "clock_kind", "frame_id"];
    let time = observation["evaluated_at_nanos"].as_u64();
    let next = newer["evaluated_at_nanos"].as_u64();
    (matches!(projection, Projection::Original) || original_valid(original))
        && original["next_invocation_id"].is_string()
        && action.result["invocation_id"] == original["next_invocation_id"]
        && domains
            .iter()
            .all(|k| observation[k].is_string() && observation[k] == newer[k])
        && time.zip(next).is_some_and(|(a, b)| a < b)
}
fn original_valid(state: &Value) -> bool {
    let observation = &state["observation"];
    let robot = &observation["robot_state"];
    let at = robot["observed_at_nanos"].as_u64();
    let until = robot["valid_until_nanos"].as_u64();
    let query = observation["evaluated_at_nanos"].as_u64();
    robot["source_id"].as_str().is_some_and(|s| !s.is_empty())
        && robot["version"].as_u64().is_some()
        && robot["version"] == state["state_version"]
        && at
            .zip(query)
            .zip(until)
            .is_some_and(|((at, query), until)| at <= query && query <= until)
}
fn entry(old: &Group<'_>, action: &Group<'_>) -> Result<Value, OpenAiError> {
    let state = &old.result;
    let observation = &state["observation"];
    Ok(
        json!({"state_turn":old.index,"consumed_action_turn":action.index,
        "call_id":old.call.id,"consumed_call_id":action.call.id,
        "native_pair_sha256":digest(&old.pair)?,
        "context_id":state["context_id"],"state_version":state["state_version"],
        "scene_revision":state["scene_revision"],"original_clock":observation["clock_id"],
        "clock_kind":observation["clock_kind"],"frame":observation["frame_id"],
        "original_observed_at_nanos":observation["robot_state"]["observed_at_nanos"],
        "original_valid_until_nanos":observation["robot_state"]["valid_until_nanos"],
        "invocation_id":action.result["invocation_id"],
        "source":"original-closed-model-journal-response-and-tool-result"}),
    )
}
/// Pure representation only. Consumption here is a data association, never authority;
/// independent original Worker/state verification remains required for physical claims.
pub(crate) fn project(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    project_versioned(messages, Projection::ContextRetired)
}
#[cfg(test)]
pub(crate) fn linked_project(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    project_versioned(messages, Projection::ContextLinked)
}
#[cfg(test)]
pub(crate) fn table_project(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    project_versioned(messages, Projection::Table)
}
#[cfg(test)]
pub(crate) fn compact_project(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    project_versioned(messages, Projection::Compact)
}
#[cfg(test)]
pub(crate) fn legacy_project(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    project_versioned(messages, Projection::Original)
}
fn project_versioned(
    messages: &[Message],
    projection: Projection,
) -> Result<(Vec<Message>, Value), OpenAiError> {
    if messages.len() < 2 || messages.len() > 2 + 2 * crate::MAX_MODEL_ATTEMPTS {
        return Err(OpenAiError::Capacity);
    }
    let all = groups(
        messages,
        matches!(
            projection,
            Projection::ContextLinked | Projection::ContextRetired
        ),
    );
    let states: Vec<_> = all.iter().filter(|g| g.call.name == "read_state").collect();
    let mut removed = Vec::new();
    let mut entries = Vec::new();
    for pair in states.windows(2) {
        let (old, new) = (pair[0], pair[1]);
        let actions: Vec<_> = all
            .iter()
            .filter(|g| old.index < g.index && g.index < new.index && g.call.name == "invoke_skill")
            .collect();
        if let [action] = actions.as_slice()
            && retired(old, new, action, projection)
        {
            removed.push(old.index);
            entries.push(entry(old, action)?);
        }
    }
    let mut manifest = json!({"profile":match projection {Projection::Original=>legacy_profile(),Projection::Compact=>compact_profile(),Projection::Table=>table_profile(),Projection::ContextLinked=>linked_profile(),Projection::ContextRetired=>profile()},"original_messages_sha256":digest(&messages)?,
        "original_message_count":messages.len(),"retired_states":entries});
    let (mut linked, references) = if matches!(
        projection,
        Projection::ContextLinked | Projection::ContextRetired
    ) {
        link_memory(messages)?
    } else {
        (messages.to_vec(), Vec::new())
    };
    if matches!(
        projection,
        Projection::ContextLinked | Projection::ContextRetired
    ) {
        manifest["context_linked_memory"] = json!(references);
    }
    if matches!(projection, Projection::ContextRetired) {
        manifest["retired_contexts"] = json!(context_window::retire(messages, &mut linked)?);
    }
    let mut output = messages[..2].to_vec();
    if !removed.is_empty() {
        let data = json!({"state_window":guide(&manifest, projection),"historical_record":true,
            "current_observation":false,"execution_authority":false,"fresh_state_required":true});
        output.push(Message::user(
            serde_json::to_string(&data).map_err(OpenAiError::Json)?,
        ));
    }
    for (index, pair) in linked[2..].chunks(2).enumerate() {
        if !removed.contains(&index) {
            output.extend_from_slice(pair);
        } else if matches!(
            projection,
            Projection::ContextLinked | Projection::ContextRetired
        ) {
            let text: Vec<_> = pair[0]
                .content
                .iter()
                .filter(|part| matches!(part, ContentPart::Text { .. }))
                .cloned()
                .collect();
            if !text.is_empty() {
                let mut assistant = pair[0].clone();
                assistant.content = text;
                output.push(assistant);
            }
        }
    }
    Ok((output, manifest))
}
fn guide(manifest: &Value, projection: Projection) -> Value {
    let mut view = manifest.clone();
    if matches!(projection, Projection::ContextRetired) {
        view.as_object_mut()
            .expect("constructed manifest")
            .remove("retired_contexts");
    }
    if matches!(
        projection,
        Projection::Compact
            | Projection::Table
            | Projection::ContextLinked
            | Projection::ContextRetired
    ) && let Some(entries) = view["retired_states"].as_array_mut()
    {
        for entry in entries {
            if let Some(object) = entry.as_object_mut() {
                for key in [
                    "call_id",
                    "consumed_call_id",
                    "native_pair_sha256",
                    "source",
                    "invocation_id",
                ] {
                    object.remove(key);
                }
            }
        }
    }
    if matches!(
        projection,
        Projection::Table | Projection::ContextLinked | Projection::ContextRetired
    ) {
        table_guide(view)
    } else {
        view
    }
}
/// Columns and dictionaries preserve every v2 historical scalar; the full manifest stays exact.
fn table_guide(mut view: Value) -> Value {
    const COLUMNS: [&str; 9] = [
        "state_turn",
        "consumed_action_turn",
        "context_id",
        "state_version",
        "scene_revision",
        "clock_ref",
        "frame_ref",
        "original_observed_at_nanos",
        "original_valid_until_nanos",
    ];
    let mut clocks = Vec::new();
    let mut frames = Vec::new();
    let rows: Vec<Value> = view["retired_states"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|entry| {
            let clock =
                json!({"clock_id":entry["original_clock"],"clock_kind":entry["clock_kind"]});
            let clock = intern(&mut clocks, clock);
            let frame = intern(&mut frames, entry["frame"].clone());
            let mut row: Vec<Value> = COLUMNS.iter().map(|key| entry[*key].clone()).collect();
            row[5] = json!(clock);
            row[6] = json!(frame);
            json!(row)
        })
        .collect();
    view["retired_state_columns"] = json!(COLUMNS);
    view["original_clocks"] = json!(clocks);
    view["original_frames"] = json!(frames);
    view["retired_states"] = json!(rows);
    view
}
fn intern(values: &mut Vec<Value>, value: Value) -> usize {
    if let Some(index) = values.iter().position(|v| *v == value) {
        return index;
    }
    let index = values.len();
    values.push(value);
    index
}
fn query_pair(pair: &[Message]) -> Option<(&str, Value)> {
    if pair.len() != 2 || pair[0].role != Role::Assistant || pair[1].role != Role::Tool {
        return None;
    }
    let mut calls = pair[0].content.iter().filter_map(|part| match part {
        ContentPart::ToolCall(call) => Some(call),
        _ => None,
    });
    let call = calls.next()?;
    if calls.next().is_some()
        || pair[0]
            .content
            .iter()
            .any(|part| !matches!(part, ContentPart::Text { .. } | ContentPart::ToolCall(_)))
    {
        return None;
    }
    let [ContentPart::ToolResult(result)] = pair[1].content.as_slice() else {
        return None;
    };
    let [ContentPart::Text { text }] = result.content.as_slice() else {
        return None;
    };
    if result.call_id != call.id || result.is_error {
        return None;
    }
    Some((&call.name, crate::json::decode(text.as_bytes()).ok()?))
}
// Only the duplicated records are replaced. Query facts, assistant text and original
// journal pairs remain exact; independently verified Context contains every record.
fn link_memory(messages: &[Message]) -> Result<(Vec<Message>, Vec<Value>), OpenAiError> {
    let mut output = messages.to_vec();
    let mut references = Vec::new();
    for (index, pair) in messages[2..].chunks_exact(2).enumerate() {
        let Some(("read_memory", memory)) = query_pair(pair) else {
            continue;
        };
        let Some(records) = memory["memory_query"]["snapshot"]["records"]
            .as_array()
            .filter(|v| !v.is_empty())
        else {
            continue;
        };
        let Some(query_digest) = memory["query_archive_digest"].as_str().filter(|s| {
            s.len() == 64
                && s.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        }) else {
            continue;
        };
        if !matches!(
            memory["memory_query"]["health"].as_str(),
            Some("Available" | "Degraded")
        ) || memory["execution_authority"] != false
            || memory["current_observation"] != false
            || memory["historical_record"] != true
            || memory["fresh_state_required"] != true
        {
            continue;
        }
        for (later, context_pair) in messages[2..].chunks_exact(2).enumerate().skip(index + 1) {
            let Some(("read_context", context)) = query_pair(context_pair) else {
                continue;
            };
            if context["context_query"]["health"] != "Recorded"
                || context["execution_authority"] != false
                || context["current_observation"] != false
                || context["historical_record"] != true
                || context["fresh_state_required"] != true
            {
                continue;
            }
            let Some(positions) = context_positions(records, query_digest, &context) else {
                continue;
            };
            let reference = json!({"memory_turn":index,"context_turn":later,
                "original_memory_pair_sha256":digest(&pair)?,"original_context_pair_sha256":digest(&context_pair)?,
                "query_archive_digest":query_digest,"entry_indices":positions});
            let mut linked_memory = memory.clone();
            linked_memory["memory_query"]["snapshot"]["records"] = json!({
                "representation":"complete-records-in-later-context-v1","reference":reference,
                "source":"original-context-packet-history-entries","historical_record":true,"execution_authority":false});
            let ContentPart::ToolResult(result) = &mut output[3 + index * 2].content[0] else {
                continue;
            };
            result.content = vec![ContentPart::text(
                serde_json::to_string(&linked_memory).map_err(OpenAiError::Json)?,
            )];
            references.push(reference);
            break;
        }
    }
    Ok((output, references))
}
fn context_positions(records: &[Value], query_digest: &str, context: &Value) -> Option<Vec<usize>> {
    let packet = crate::original_context_packet(&context["context_query"]["packet"]).ok()?;
    let raw_digest = packet["history"]["query"]["digest"].as_array()?;
    let expected_digest: Option<Vec<u8>> = raw_digest
        .iter()
        .map(|v| u8::try_from(v.as_u64()?).ok())
        .collect();
    let expected_digest = expected_digest.filter(|v| v.len() == 32)?;
    let expected: String = expected_digest
        .iter()
        .flat_map(|b| {
            let digits = b"0123456789abcdef";
            [
                char::from(digits[usize::from(b >> 4)]),
                char::from(digits[usize::from(b & 15)]),
            ]
        })
        .collect();
    if expected != query_digest {
        return None;
    }
    let entries = packet["history"]["entries"].as_array()?;
    records
        .iter()
        .map(|record| {
            let positions: Vec<_> = entries
                .iter()
                .enumerate()
                .filter(|(_, entry)| entry.get("record") == Some(record))
                .map(|(i, _)| i)
                .collect();
            match positions.as_slice() {
                [position] => Some(*position),
                _ => None,
            }
        })
        .collect()
}
pub(crate) fn attach(
    request: &mut runifold::model::ModelRequest,
    messages: &[Message],
) -> Result<(), OpenAiError> {
    let (projected, manifest) = project(messages)?;
    request.messages = projected;
    request.metadata.insert(KEY.into(), manifest);
    Ok(())
}
fn require_native_choice(request: &runifold::model::ModelRequest) -> Result<(), BrainRecordError> {
    let expected = if let [tool] = request.tools.as_slice() {
        runifold::model::ToolChoice::Named {
            name: tool.name.clone(),
        }
    } else {
        runifold::model::ToolChoice::Required
    };
    if request.tool_choice != expected {
        return Err(BrainRecordError::Binding);
    }
    Ok(())
}
fn verify_required(
    root: &BrainRecord,
    request: &runifold::model::ModelRequest,
    messages: &[Message],
) -> Result<(), BrainRecordError> {
    require_native_choice(request)?;
    if root.payload()["message_window_profile"] == learning_search_outcome_profile() {
        let (messages, manifest) =
            search_outcome::view(request, messages).map_err(BrainRecordError::ModelBoundary)?;
        return compare_request(request, &messages, Some(&manifest));
    }
    if root.payload()["message_window_profile"] == learning_reference_role_profile() {
        let (messages, manifest) =
            reference_role::view(request, messages).map_err(BrainRecordError::ModelBoundary)?;
        return compare_request(request, &messages, Some(&manifest));
    }
    if root.payload()["message_window_profile"] == learning_reference_alternatives_profile() {
        let (messages, manifest) = reference_alternatives::view(request, messages)
            .map_err(BrainRecordError::ModelBoundary)?;
        return compare_request(request, &messages, Some(&manifest));
    }
    if root.payload()["message_window_profile"] == learning_candidate_material_profile() {
        let (messages, manifest) =
            candidate_material::view(request, messages).map_err(BrainRecordError::ModelBoundary)?;
        return compare_request(request, &messages, Some(&manifest));
    }
    if root.payload()["message_window_profile"] == learning_candidate_budget_profile() {
        let (messages, manifest) =
            candidate_budget::view(request, messages).map_err(BrainRecordError::ModelBoundary)?;
        return compare_request(request, &messages, Some(&manifest));
    }
    if root.payload()["message_window_profile"] == learning_review_correction_profile() {
        let (messages, manifest) =
            review_correction::view(request, messages).map_err(BrainRecordError::ModelBoundary)?;
        return compare_request(request, &messages, Some(&manifest));
    }
    if root.payload()["message_window_profile"] == learning_candidate_reference_profile() {
        let (messages, manifest) = candidate_reference::view(request, messages)
            .map_err(BrainRecordError::ModelBoundary)?;
        return compare_request(request, &messages, Some(&manifest));
    }
    if root.payload()["message_window_profile"] == learning_evidence_pairs_profile() {
        let (messages, manifest) =
            evidence_pairs::view(request, messages).map_err(BrainRecordError::ModelBoundary)?;
        return compare_request(request, &messages, Some(&manifest));
    }
    if root.payload()["message_window_profile"] == learning_search_balance_profile() {
        let (messages, manifest) =
            search_balance::view(request, messages).map_err(BrainRecordError::ModelBoundary)?;
        return compare_request(request, &messages, Some(&manifest));
    }
    if root.payload()["message_window_profile"] == learning_review_duplicates_profile() {
        let (messages, manifest) =
            review_duplicates::view(request, messages).map_err(BrainRecordError::ModelBoundary)?;
        return compare_request(request, &messages, Some(&manifest));
    }
    if root.payload()["message_window_profile"] == learning_research_choice_profile() {
        let (messages, manifest) =
            research_choice::view(request, messages).map_err(BrainRecordError::ModelBoundary)?;
        return compare_request(request, &messages, Some(&manifest));
    }
    if root.payload()["message_window_profile"] == learning_strict_tools_profile() {
        let (messages, manifest) =
            strict_tools::view(request, messages).map_err(BrainRecordError::ModelBoundary)?;
        return compare_request(request, &messages, Some(&manifest));
    }
    if root.payload()["message_window_profile"] == learning_source_handles_profile() {
        let (messages, manifest) =
            source_handles::view(request, messages).map_err(BrainRecordError::ModelBoundary)?;
        return compare_request(request, &messages, Some(&manifest));
    }
    if root.payload()["message_window_profile"] == learning_read_budget_profile() {
        let (messages, manifest) =
            read_budget::view(request, messages).map_err(BrainRecordError::ModelBoundary)?;
        return compare_request(request, &messages, Some(&manifest));
    }
    verify_previous_required(root, request, messages)
}
fn verify_previous_required(
    root: &BrainRecord,
    request: &runifold::model::ModelRequest,
    messages: &[Message],
) -> Result<(), BrainRecordError> {
    if root.payload()["message_window_profile"] == learning_literal_source_profile() {
        let (messages, manifest) =
            literal_source::view(request, messages).map_err(BrainRecordError::ModelBoundary)?;
        return compare_request(request, &messages, Some(&manifest));
    }
    if root.payload()["message_window_profile"] == learning_search_scope_profile() {
        let (messages, manifest) =
            search_scope::view(request, messages).map_err(BrainRecordError::ModelBoundary)?;
        return compare_request(request, &messages, Some(&manifest));
    }
    if root.payload()["message_window_profile"] == learning_research_decision_profile() {
        let (messages, manifest) =
            research_decision::view(request, messages).map_err(BrainRecordError::ModelBoundary)?;
        return compare_request(request, &messages, Some(&manifest));
    }
    if root.payload()["message_window_profile"] == learning_review_arguments_profile() {
        let (messages, manifest) =
            review_arguments::view(request, messages).map_err(BrainRecordError::ModelBoundary)?;
        return compare_request(request, &messages, Some(&manifest));
    }
    if root.payload()["message_window_profile"] == learning_document_progress_profile() {
        let (messages, manifest) =
            document_progress::view(request, messages).map_err(BrainRecordError::ModelBoundary)?;
        return compare_request(request, &messages, Some(&manifest));
    }
    if root.payload()["message_window_profile"] == learning_reviewed_sources_profile() {
        let (messages, manifest) =
            reviewed_sources::view(request, messages).map_err(BrainRecordError::ModelBoundary)?;
        return compare_request(request, &messages, Some(&manifest));
    }
    if root.payload()["message_window_profile"] == learning_retained_reference_profile() {
        let (messages, manifest) =
            retained_reference::view(request, messages).map_err(BrainRecordError::ModelBoundary)?;
        return compare_request(request, &messages, Some(&manifest));
    }
    if root.payload()["message_window_profile"] == learning_native_selections_profile() {
        let (messages, manifest) =
            native_selections::view(request, messages).map_err(BrainRecordError::ModelBoundary)?;
        return compare_request(request, &messages, Some(&manifest));
    }
    if root.payload()["message_window_profile"] == learning_evidence_research_window_profile() {
        let (messages, manifest) =
            research_window::view(request, messages).map_err(BrainRecordError::ModelBoundary)?;
        return compare_request(request, &messages, Some(&manifest));
    }
    if root.payload()["message_window_profile"] == learning_evidence_shared_metadata_profile() {
        let (messages, manifest) =
            shared_metadata::view(request, messages).map_err(BrainRecordError::ModelBoundary)?;
        return compare_request(request, &messages, Some(&manifest));
    }
    if root.payload()["message_window_profile"] == learning_evidence_query_contract_profile() {
        let (messages, manifest) =
            query_contract::view(request, messages).map_err(BrainRecordError::ModelBoundary)?;
        return compare_request(request, &messages, Some(&manifest));
    }
    if root.payload()["message_window_profile"]
        == learning_evidence_compact_decision_state_profile()
    {
        let (messages, manifest) = compact_decision_state::view(request, messages)
            .map_err(BrainRecordError::ModelBoundary)?;
        return compare_request(request, &messages, Some(&manifest));
    }
    if root.payload()["message_window_profile"] == learning_evidence_decision_state_profile() {
        let (messages, manifest) =
            decision_state::view(request, messages).map_err(BrainRecordError::ModelBoundary)?;
        return compare_request(request, &messages, Some(&manifest));
    }

    if root.payload()["message_window_profile"] == learning_evidence_tool_purpose_profile() {
        let (messages, manifest) =
            tool_purpose::view(request, messages).map_err(BrainRecordError::ModelBoundary)?;
        return compare_request(request, &messages, Some(&manifest));
    }
    if root.payload()["message_window_profile"] == learning_evidence_source_stage_profile() {
        let (messages, manifest) =
            offer_view::view(request, messages).map_err(BrainRecordError::ModelBoundary)?;
        return compare_request(request, &messages, Some(&manifest));
    }
    if root.payload()["message_window_profile"] == learning_evidence_context_ledger_profile() {
        let (messages, manifest) =
            context_ledger::view(request, messages).map_err(BrainRecordError::ModelBoundary)?;
        return compare_request(request, &messages, Some(&manifest));
    }
    if root.payload()["message_window_profile"] == learning_evidence_read_view_profile() {
        let (messages, manifest) = learning_window::evidence_read_view(request, messages)
            .map_err(BrainRecordError::ModelBoundary)?;
        return compare_request(request, &messages, Some(&manifest));
    }
    if root.payload()["message_window_profile"] == learning_evidence_progress_profile() {
        let (messages, manifest) = learning_window::evidence_progress_view(request, messages)
            .map_err(BrainRecordError::ModelBoundary)?;
        return compare_request(request, &messages, Some(&manifest));
    }
    let (messages, mut manifest) =
        proposal_recovery::view(request, messages).map_err(BrainRecordError::ModelBoundary)?;
    manifest["profile"] = learning_evidence_required_profile();
    compare_request(request, &messages, Some(&manifest))
}
pub(crate) fn verify(
    root: &BrainRecord,
    request: &runifold::model::ModelRequest,
    messages: &[Message],
) -> Result<(), BrainRecordError> {
    let (expected, manifest) = if recorded(root)? {
        if requires_tool(root) {
            return verify_required(root, request, messages);
        }
        if root.payload()["message_window_profile"] == learning_evidence_recovery_profile() {
            let (messages, manifest) = proposal_recovery::view(request, messages)
                .map_err(BrainRecordError::ModelBoundary)?;
            return compare_request(request, &messages, Some(&manifest));
        }
        if root.payload()["message_window_profile"] == learning_evidence_thin_profile() {
            let (messages, manifest) =
                thin_decision::view(request, messages).map_err(BrainRecordError::ModelBoundary)?;
            return compare_request(request, &messages, Some(&manifest));
        }
        if root.payload()["message_window_profile"] == learning_evidence_offers_profile() {
            let (messages, manifest) =
                current_offer::view(request, messages).map_err(BrainRecordError::ModelBoundary)?;
            return compare_request(request, &messages, Some(&manifest));
        }
        if root.payload()["message_window_profile"] == learning_evidence_notes_profile() {
            let (messages, manifest) = learning_window::evidence_notes_project(messages)
                .map_err(BrainRecordError::ModelBoundary)?;
            return compare_request(request, &messages, Some(&manifest));
        }
        if root.payload()["message_window_profile"] == learning_evidence_stream_profile() {
            let (messages, manifest) = learning_window::evidence_stream_project(messages)
                .map_err(BrainRecordError::ModelBoundary)?;
            return compare_request(request, &messages, Some(&manifest));
        }
        if root.payload()["message_window_profile"] == learning_evidence_dictionary_profile() {
            let (messages, manifest) = learning_window::evidence_dictionary_project(messages)
                .map_err(BrainRecordError::ModelBoundary)?;
            return compare_request(request, &messages, Some(&manifest));
        }
        if root.payload()["message_window_profile"] == learning_evidence_profile() {
            let (messages, manifest) = learning_window::evidence_project(messages)
                .map_err(BrainRecordError::ModelBoundary)?;
            return compare_request(request, &messages, Some(&manifest));
        }
        if root.payload()["message_window_profile"] == learning_profile()
            || root.payload()["message_window_profile"] == learning_compact_profile()
            || root.payload()["message_window_profile"] == learning_feedback_profile()
        {
            let result = if root.payload()["message_window_profile"] == learning_feedback_profile()
            {
                learning_window::feedback_project(messages)
            } else if root.payload()["message_window_profile"] == learning_compact_profile() {
                learning_window::compact_project(messages)
            } else {
                learning_window::project(messages)
            };
            let (messages, manifest) = result.map_err(BrainRecordError::ModelBoundary)?;
            return compare_request(request, &messages, Some(&manifest));
        }
        let projection = if root.payload()["message_window_profile"] == legacy_profile() {
            Projection::Original
        } else if root.payload()["message_window_profile"] == compact_profile() {
            Projection::Compact
        } else if root.payload()["message_window_profile"] == profile() {
            Projection::ContextRetired
        } else if root.payload()["message_window_profile"] == linked_profile() {
            Projection::ContextLinked
        } else {
            Projection::Table
        };
        let (m, v) =
            project_versioned(messages, projection).map_err(BrainRecordError::ModelBoundary)?;
        (m, Some(v))
    } else {
        (messages.to_vec(), None)
    };
    compare_request(request, &expected, manifest.as_ref())
}
pub(crate) fn expand_learning_result(value: &Value) -> Result<Value, OpenAiError> {
    learning_window::expand_result(value)
}
fn compare_request(
    request: &runifold::model::ModelRequest,
    expected: &[Message],
    manifest: Option<&Value>,
) -> Result<(), BrainRecordError> {
    if serde_json::to_value(&request.messages).map_err(BrainRecordError::Json)?
        != serde_json::to_value(expected).map_err(BrainRecordError::Json)?
        || request.metadata.get(KEY) != manifest
    {
        return Err(BrainRecordError::Binding);
    }
    Ok(())
}

pub(crate) fn exact_evidence_value(raw: &str) -> Result<Value, OpenAiError> {
    learning_window::exact_evidence_value(raw)
}

#[path = "brain_learning_offer.rs"]
mod current_offer;
pub(crate) fn attach_current_offer(
    request: &mut runifold::model::ModelRequest,
    messages: &[Message],
) -> Result<(), OpenAiError> {
    if search_outcome::recorded(request) {
        return search_outcome::attach(request, messages);
    }
    if reference_role::recorded(request) {
        return reference_role::attach(request, messages);
    }
    if reference_alternatives::recorded(request) {
        return reference_alternatives::attach(request, messages);
    }
    if candidate_material::recorded(request) {
        return candidate_material::attach(request, messages);
    }
    if candidate_budget::recorded(request) {
        return candidate_budget::attach(request, messages);
    }
    if review_correction::recorded(request) {
        return review_correction::attach(request, messages);
    }
    if candidate_reference::recorded(request) {
        return candidate_reference::attach(request, messages);
    }
    if evidence_pairs::recorded(request) {
        return evidence_pairs::attach(request, messages);
    }
    if search_balance::recorded(request) {
        return search_balance::attach(request, messages);
    }
    if review_duplicates::recorded(request) {
        return review_duplicates::attach(request, messages);
    }
    if research_choice::recorded(request) {
        return research_choice::attach(request, messages);
    }
    if strict_tools::recorded(request) {
        return strict_tools::attach(request, messages);
    }
    if source_handles::recorded(request) {
        return source_handles::attach(request, messages);
    }
    if request
        .metadata
        .get(KEY)
        .is_some_and(|m| m["profile"] == learning_read_budget_profile())
    {
        return read_budget::attach(request, messages);
    }
    if request
        .metadata
        .get(KEY)
        .is_some_and(|m| m["profile"] == learning_literal_source_profile())
    {
        return literal_source::attach(request, messages);
    }
    attach_previous_offer(request, messages)
}
fn attach_previous_offer(
    request: &mut runifold::model::ModelRequest,
    messages: &[Message],
) -> Result<(), OpenAiError> {
    let profile = request.metadata.get(KEY).map(|m| m["profile"].clone());
    if profile == Some(learning_search_scope_profile()) {
        return search_scope::attach(request, messages);
    }
    if profile == Some(learning_research_decision_profile()) {
        return research_decision::attach(request, messages);
    }
    if profile == Some(learning_review_arguments_profile()) {
        return review_arguments::attach(request, messages);
    }
    if request
        .metadata
        .get(KEY)
        .is_some_and(|m| m["profile"] == learning_document_progress_profile())
    {
        return document_progress::attach(request, messages);
    }
    if request
        .metadata
        .get(KEY)
        .is_some_and(|m| m["profile"] == learning_reviewed_sources_profile())
    {
        return reviewed_sources::attach(request, messages);
    }
    if request
        .metadata
        .get(KEY)
        .is_some_and(|m| m["profile"] == learning_retained_reference_profile())
    {
        return retained_reference::attach(request, messages);
    }
    if request
        .metadata
        .get(KEY)
        .is_some_and(|m| m["profile"] == learning_native_selections_profile())
    {
        return native_selections::attach(request, messages);
    }
    if request
        .metadata
        .get(KEY)
        .is_some_and(|m| m["profile"] == learning_evidence_research_window_profile())
    {
        return research_window::attach(request, messages);
    }
    if request
        .metadata
        .get(KEY)
        .is_some_and(|m| m["profile"] == learning_evidence_shared_metadata_profile())
    {
        return shared_metadata::attach(request, messages);
    }
    if request
        .metadata
        .get(KEY)
        .is_some_and(|m| m["profile"] == learning_evidence_query_contract_profile())
    {
        return query_contract::attach(request, messages);
    }
    if request
        .metadata
        .get(KEY)
        .is_some_and(|m| m["profile"] == learning_evidence_compact_decision_state_profile())
    {
        return decision_state::attach(request, messages);
    }
    if request
        .metadata
        .get(KEY)
        .is_some_and(|m| m["profile"] == learning_evidence_decision_state_profile())
    {
        return decision_state::attach(request, messages);
    }
    if request
        .metadata
        .get(KEY)
        .is_some_and(|m| m["profile"] == learning_evidence_tool_purpose_profile())
    {
        return tool_purpose::attach(request, messages);
    }
    if request
        .metadata
        .get(KEY)
        .is_some_and(|m| m["profile"] == learning_evidence_source_stage_profile())
    {
        return offer_view::attach(request, messages);
    }
    if request.metadata.get(KEY).is_some_and(|m| {
        m["profile"] == learning_evidence_recovery_profile()
            || m["profile"] == learning_evidence_required_profile()
            || m["profile"] == learning_evidence_progress_profile()
            || m["profile"] == learning_evidence_read_view_profile()
            || m["profile"] == learning_evidence_context_ledger_profile()
    }) {
        proposal_recovery::attach(request, messages)
    } else {
        current_offer::attach(request, messages)
    }
}

#[path = "brain_learning_thin_decision.rs"]
mod thin_decision;

#[path = "brain_learning_proposal_recovery.rs"]
mod proposal_recovery;

#[path = "brain_learning_context_ledger.rs"]
mod context_ledger;

#[path = "brain_learning_offer_view.rs"]
mod offer_view;

#[path = "brain_learning_tool_purpose.rs"]
mod tool_purpose;

#[path = "brain_learning_decision_state.rs"]
mod decision_state;

#[path = "brain_learning_compact_decision_state.rs"]
mod compact_decision_state;

#[path = "brain_learning_query_contract.rs"]
mod query_contract;

#[path = "brain_learning_shared_metadata.rs"]
mod shared_metadata;

#[path = "brain_learning_research_window.rs"]
pub(super) mod research_window;
pub(crate) fn learning_evidence_research_window_profile() -> Value {
    json!({"version":26,"method":"source-linked-paid-research-reading-view-v1","maximum_history_bytes":HistoryMode::LearningEvidenceSharedMetadata.capacity()})
}

#[cfg(test)]
pub(crate) fn preview_research_read_window(
    request: &runifold::model::ModelRequest,
    messages: &[Message],
) -> Result<(Vec<Message>, Value), OpenAiError> {
    research_window::view(request, messages)
}
pub(crate) fn research_read_window_contains(messages: &[Message], expected: &Message) -> bool {
    literal_source::expanded_messages(messages)
        .is_ok_and(|m| research_window::contains(&m, expected))
}

#[path = "brain_learning_native_selections.rs"]
mod native_selections;
pub(crate) fn learning_native_selections_profile() -> Value {
    json!({"version":27,"method":"literal-native-reference-selections-v1","maximum_history_bytes":HistoryMode::LearningEvidenceSharedMetadata.capacity()})
}

#[path = "brain_learning_retained_reference.rs"]
mod retained_reference;
pub(crate) fn learning_retained_reference_profile() -> Value {
    json!({"version":28,"method":"delivered-alternative-catalog-and-single-reference-body-v1","maximum_history_bytes":HistoryMode::LearningEvidenceSharedMetadata.capacity()})
}

#[path = "brain_learning_reviewed_sources.rs"]
mod reviewed_sources;
pub(crate) fn learning_reviewed_sources_profile() -> Value {
    json!({"version":29,"method":"paid-review-source-catalog-v1","maximum_history_bytes":HistoryMode::LearningReviewedSources.capacity()})
}

#[path = "brain_learning_document_progress.rs"]
mod document_progress;
pub(crate) fn learning_document_progress_profile() -> Value {
    json!({"version":30,"method":"bounded-literal-document-reading-progress-v1","maximum_history_bytes":HistoryMode::LearningDocumentProgress.capacity()})
}

pub(crate) fn document_progress_contains(messages: &[Message], expected: &Message) -> bool {
    literal_source::expanded_messages(messages)
        .is_ok_and(|m| document_progress::contains(&m, expected))
}

#[path = "brain_learning_review_arguments.rs"]
mod review_arguments;
pub(crate) fn learning_review_arguments_profile() -> Value {
    json!({"version":31,"method":"literal-retained-span-review-selection-v1","maximum_history_bytes":HistoryMode::LearningReviewArguments.capacity()})
}

#[path = "brain_learning_research_decision.rs"]
mod research_decision;
pub(crate) fn learning_research_decision_profile() -> Value {
    json!({"version":32,"method":"observed-source-query-decision-v1","maximum_history_bytes":HistoryMode::LearningResearchDecision.capacity()})
}

#[path = "brain_learning_search_scope.rs"]
mod search_scope;
pub(crate) fn learning_search_scope_profile() -> Value {
    json!({"version":33,"method":"original-search-field-conjunction-v1","maximum_history_bytes":HistoryMode::LearningSearchScope.capacity()})
}

#[cfg(test)]
pub(crate) fn search_scope_observations(messages: &[Message]) -> Option<Value> {
    search_scope::observations(messages)
}

#[path = "brain_learning_literal_source.rs"]
mod literal_source;
pub(crate) fn learning_literal_source_profile() -> Value {
    json!({"version":34,"method":"literal-source-message-and-shared-correlations-v1","maximum_history_bytes":HistoryMode::LearningLiteralSource.capacity()})
}
#[cfg(test)]
pub(crate) fn literal_source_expanded_messages(
    messages: &[Message],
) -> Result<Vec<Message>, OpenAiError> {
    literal_source::expanded_messages(messages)
}

#[path = "brain_learning_read_budget.rs"]
mod read_budget;
pub(crate) fn learning_read_budget_profile() -> Value {
    json!({"version":35,"method":"complete-current-read-with-bounded-retention-v1","maximum_history_bytes":HistoryMode::LearningReadBudget.capacity(),"maximum_research_read_bytes":1024,"maximum_retained_text_bytes":2048})
}
pub(crate) fn narrow_model_read_schema(schema: &mut Value) {
    read_budget::narrow(schema);
}
pub(crate) fn model_read_exceeds(arguments: &crate::ToolArguments) -> bool {
    read_budget::exceeds(arguments)
}
pub(crate) fn read_budget_request(request: &runifold::model::ModelRequest) -> bool {
    read_budget::recorded(request)
}

#[path = "brain_learning_source_handles.rs"]
mod source_handles;
pub(crate) fn learning_source_handles_profile() -> Value {
    json!({"version":36,"method":"task-source-handle-resolution-v1","maximum_history_bytes":HistoryMode::LearningSourceHandles.capacity(),"maximum_research_read_bytes":1024,"maximum_retained_text_bytes":2048,"maximum_task_sources":6})
}
pub(crate) fn source_handles_request(request: &runifold::model::ModelRequest) -> bool {
    source_handles::recorded(request)
}
pub(crate) fn source_handles_schema(schema: &mut Value) {
    source_handles::schema(schema);
}
pub(crate) fn resolve_source_arguments(
    name: &str,
    arguments: &Value,
    messages: &[Message],
) -> Result<Value, OpenAiError> {
    source_handles::resolve(name, arguments, &source_handles::registry(messages)?)
}
pub(crate) fn resolve_source_call(
    request: &runifold::model::ModelRequest,
    call: &runifold::model::ToolCall,
) -> Result<runifold::model::ToolCall, OpenAiError> {
    source_handles::resolve_call(request, call)
}

#[path = "brain_learning_strict_tools.rs"]
mod strict_tools;
pub(crate) fn learning_strict_tools_profile() -> Value {
    json!({"version":37,"method":"provider-strict-native-tools-v1","maximum_history_bytes":HistoryMode::LearningStrictTools.capacity(),"maximum_research_read_bytes":1024,"maximum_retained_text_bytes":2048,"maximum_task_sources":6,"strict_encoding_required":true})
}
pub(crate) fn strict_tools_request(request: &runifold::model::ModelRequest) -> bool {
    strict_tools::recorded(request)
}
pub(crate) fn strict_tools_schema(schema: &mut Value, provider: &str) -> Result<(), OpenAiError> {
    strict_tools::schema(schema, provider)
}
pub(crate) fn strict_tools_metadata(
    provider: &str,
) -> Result<std::collections::BTreeMap<String, Value>, OpenAiError> {
    strict_tools::metadata(provider)
}
pub(crate) const DEEPSEEK_STRICT_ENDPOINT: &str = strict_tools::DEEPSEEK_BETA;

#[path = "brain_learning_research_choice.rs"]
mod research_choice;
pub(crate) fn learning_research_choice_profile() -> Value {
    json!({"version":38,"method":"bounded-research-choice-v1","maximum_history_bytes":HistoryMode::LearningResearchChoice.capacity(),"maximum_research_read_bytes":1024,"maximum_retained_text_bytes":2048,"maximum_task_sources":6,"strict_encoding_required":true})
}

#[path = "brain_learning_review_duplicates.rs"]
mod review_duplicates;
pub(crate) fn learning_review_duplicates_profile() -> Value {
    json!({"version":39,"method":"review-duplicates-v1","maximum_history_bytes":HistoryMode::LearningReviewDuplicates.capacity(),"maximum_research_read_bytes":1024,"maximum_retained_text_bytes":2048,"maximum_task_sources":6,"strict_encoding_required":true})
}

#[path = "brain_learning_search_balance.rs"]
mod search_balance;
pub(crate) fn learning_search_balance_profile() -> Value {
    json!({"version":40,"method":"research-recovery-v1","maximum_history_bytes":HistoryMode::LearningSearchBalance.capacity(),"maximum_research_read_bytes":1024,"maximum_retained_text_bytes":2048,"maximum_task_sources":6,"strict_encoding_required":true,"typed_context_budget":true})
}

#[cfg(test)]
pub(crate) fn search_budget_snapshot(messages: &[Message]) -> Option<Value> {
    search_balance::budget(messages)
}

#[path = "brain_learning_evidence_pairs.rs"]
mod evidence_pairs;
pub(crate) fn learning_evidence_pairs_profile() -> Value {
    json!({"version":41,"method":"evidence-field-pairs-v1","maximum_history_bytes":HistoryMode::LearningEvidencePairs.capacity(),"maximum_research_read_bytes":1024,"maximum_retained_text_bytes":2048,"maximum_task_sources":6,"strict_encoding_required":true,"typed_context_budget":true})
}
#[cfg(test)]
pub(crate) fn evidence_pairs_restore(messages: &[Message]) -> Result<Vec<Message>, OpenAiError> {
    evidence_pairs::restore(messages)
}

#[path = "brain_learning_candidate_reference.rs"]
mod candidate_reference;
pub(crate) fn learning_candidate_reference_profile() -> Value {
    json!({"version":42,"method":"candidate-reference-v1","maximum_history_bytes":HistoryMode::LearningCandidateReference.capacity(),"maximum_research_read_bytes":1024,"maximum_retained_text_bytes":2048,"maximum_task_sources":6,"strict_encoding_required":true,"typed_context_budget":true})
}

#[path = "brain_learning_review_correction.rs"]
mod review_correction;
pub(crate) fn learning_review_correction_profile() -> Value {
    json!({"version":43,"method":"literal-review-correction-v1","maximum_history_bytes":HistoryMode::LearningReviewCorrection.capacity(),"maximum_research_read_bytes":1024,"maximum_retained_text_bytes":2048,"maximum_task_sources":6,"strict_encoding_required":true,"typed_context_budget":true})
}
#[cfg(test)]
pub(crate) fn correction_unpool(messages: &[Message]) -> Result<Vec<Message>, OpenAiError> {
    evidence_pairs::restore(messages)
}
#[cfg(test)]
pub(crate) fn correction_restore(messages: &[Message]) -> Result<Vec<Message>, OpenAiError> {
    review_correction::restore(&evidence_pairs::restore(messages)?)
}

#[path = "brain_learning_candidate_budget.rs"]
mod candidate_budget;
pub(crate) fn learning_candidate_budget_profile() -> Value {
    json!({"version":44,"method":"candidate-call-budget-literal-ranges-v1","maximum_history_bytes":HistoryMode::LearningCandidateBudget.capacity(),"maximum_research_read_bytes":1024,"maximum_retained_text_bytes":2048,"maximum_task_sources":6,"strict_encoding_required":true,"typed_context_budget":true})
}

#[cfg(test)]
pub(crate) fn candidate_budget_balance(messages: &[Message]) -> Option<Value> {
    candidate_budget::balance(messages)
}

#[path = "brain_learning_byte_table.rs"]
mod byte_table;
#[path = "brain_learning_candidate_material.rs"]
mod candidate_material;
pub(crate) fn learning_candidate_material_profile() -> Value {
    json!({"version":45,"method":"candidate-working-review-v1","maximum_history_bytes":HistoryMode::LearningCandidateMaterial.capacity(),"maximum_research_read_bytes":1024,"maximum_retained_text_bytes":2048,"maximum_task_sources":6,"strict_encoding_required":true,"typed_context_budget":true})
}
#[cfg(test)]
pub(crate) fn candidate_working_review(messages: &[Message]) -> Option<Value> {
    candidate_reference::working_review(messages)
}

#[path = "brain_learning_reference_alternatives.rs"]
mod reference_alternatives;
pub(crate) fn learning_reference_alternatives_profile() -> Value {
    json!({"version":46,"method":"reference-alternatives-v1","maximum_history_bytes":HistoryMode::LearningReferenceAlternatives.capacity(),"maximum_research_read_bytes":1024,"maximum_retained_text_bytes":2048,"maximum_task_sources":6,"strict_encoding_required":true,"typed_context_budget":true})
}
#[cfg(test)]
pub(crate) fn reference_alternatives_budget(messages: &[Message]) -> Option<Value> {
    reference_alternatives::budget(messages)
}

#[path = "brain_learning_reference_role.rs"]
mod reference_role;
pub(crate) fn learning_reference_role_profile() -> Value {
    json!({"version":47,"method":"reference-record-role-v1","maximum_history_bytes":HistoryMode::LearningReferenceRole.capacity(),"maximum_research_read_bytes":1024,"maximum_retained_text_bytes":2048,"maximum_task_sources":6,"strict_encoding_required":true,"typed_context_budget":true})
}
#[cfg(test)]
pub(crate) fn reference_role_available(messages: &[Message]) -> bool {
    reference_role::available(messages)
}

#[path = "brain_learning_search_outcome.rs"]
mod search_outcome;
pub(crate) fn learning_search_outcome_profile() -> Value {
    json!({"version":48,"method":"search-outcome-v1","maximum_history_bytes":HistoryMode::LearningSearchOutcome.capacity(),"maximum_research_read_bytes":1024,"maximum_retained_text_bytes":2048,"maximum_task_sources":6,"strict_encoding_required":true,"typed_context_budget":true,"original_journal_required":true})
}
pub(crate) fn search_outcome_has_reference(request: &runifold::model::ModelRequest) -> bool {
    search_outcome::has_reference(request)
}
pub(crate) fn search_outcome_restore(
    request: &runifold::model::ModelRequest,
    messages: &[Message],
) -> Result<Vec<Message>, OpenAiError> {
    search_outcome::restore(request, messages)
}
