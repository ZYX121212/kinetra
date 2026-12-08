//! Explicit original recording class; never changes a legacy root's budget.
use crate::{AllowedTools, BrainRecord, BrainRecordError, ToolKind};
use serde_json::{Value, json};
pub(crate) const LEARNING_TOKENS: u64 = 250_000;
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Navigation,
    Learning,
    LearningMemory,
    LearningMemoryCompact,
    LearningContext,
    LearningContextWindow,
    LearningContextRecovery,
    LearningEvidence,
    LearningResearch,
    LearningReference,
    LearningReferenceReview,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct ConversationRules {
    pub(crate) history: crate::brain::window::HistoryMode,
    pub(crate) proposals: crate::tools::ProposalMode,
    pub(crate) maximum_correction_tools: usize,
}
impl Mode {
    pub(crate) const fn supports_memory_history(self) -> bool {
        matches!(
            self,
            Self::LearningMemory
                | Self::LearningMemoryCompact
                | Self::LearningContext
                | Self::LearningContextWindow
                | Self::LearningContextRecovery
                | Self::LearningEvidence
                | Self::LearningResearch
                | Self::LearningReference
                | Self::LearningReferenceReview
        )
    }
    pub(crate) const fn is_evidence(self) -> bool {
        matches!(
            self,
            Self::LearningEvidence
                | Self::LearningResearch
                | Self::LearningReference
                | Self::LearningReferenceReview
        )
    }
    pub(crate) fn annotate(self, root: &mut Value) {
        let name = match self {
            Self::Navigation => return,
            Self::Learning => "bounded-learning-v1",
            Self::LearningMemory => "bounded-learning-memory-v1",
            Self::LearningMemoryCompact => "bounded-learning-memory-v2",
            Self::LearningContext => "bounded-learning-context-v1",
            Self::LearningContextWindow => "bounded-learning-context-v2",
            Self::LearningContextRecovery => "bounded-learning-context-v3",
            Self::LearningEvidence => "bounded-learning-context-v4",
            Self::LearningResearch => "bounded-learning-context-v5",
            Self::LearningReference => "bounded-learning-context-v6",
            Self::LearningReferenceReview => "bounded-learning-context-v7",
        };
        root["conversation_profile"] = json!({"name":name,"maximum_tokens":LEARNING_TOKENS});
    }
    pub(crate) fn read(root: &BrainRecord) -> Result<Self, BrainRecordError> {
        match root.payload().get("conversation_profile") {
            None => Ok(Self::Navigation),
            Some(value)
                if *value
                    == json!({"name":"bounded-learning-v1","maximum_tokens":LEARNING_TOKENS}) =>
            {
                Ok(Self::Learning)
            }
            Some(value)
                if *value
                    == json!({"name":"bounded-learning-memory-v1","maximum_tokens":LEARNING_TOKENS}) =>
            {
                Ok(Self::LearningMemory)
            }
            Some(value)
                if *value
                    == json!({"name":"bounded-learning-memory-v2","maximum_tokens":LEARNING_TOKENS}) =>
            {
                Ok(Self::LearningMemoryCompact)
            }
            Some(value)
                if *value
                    == json!({"name":"bounded-learning-context-v1","maximum_tokens":LEARNING_TOKENS}) =>
            {
                Ok(Self::LearningContext)
            }
            Some(value)
                if *value
                    == json!({"name":"bounded-learning-context-v2","maximum_tokens":LEARNING_TOKENS}) =>
            {
                Ok(Self::LearningContextWindow)
            }
            Some(value)
                if *value
                    == json!({"name":"bounded-learning-context-v3","maximum_tokens":LEARNING_TOKENS}) =>
            {
                Ok(Self::LearningContextRecovery)
            }
            Some(value)
                if *value
                    == json!({"name":"bounded-learning-context-v4","maximum_tokens":LEARNING_TOKENS}) =>
            {
                Ok(Self::LearningEvidence)
            }
            Some(value)
                if *value
                    == json!({"name":"bounded-learning-context-v5","maximum_tokens":LEARNING_TOKENS}) =>
            {
                Ok(Self::LearningResearch)
            }
            Some(value)
                if *value
                    == json!({"name":"bounded-learning-context-v6","maximum_tokens":LEARNING_TOKENS}) =>
            {
                Ok(Self::LearningReference)
            }
            Some(value)
                if *value
                    == json!({"name":"bounded-learning-context-v7","maximum_tokens":LEARNING_TOKENS}) =>
            {
                Ok(Self::LearningReferenceReview)
            }
            _ => Err(BrainRecordError::Binding),
        }
    }
    pub(crate) fn check_maximum(self, maximum: u64) -> Result<(), BrainRecordError> {
        if match self {
            Self::Navigation => maximum == 0 || maximum > crate::MAX_TOTAL_TOKENS,
            Self::Learning
            | Self::LearningMemory
            | Self::LearningMemoryCompact
            | Self::LearningContext
            | Self::LearningContextWindow
            | Self::LearningContextRecovery
            | Self::LearningEvidence
            | Self::LearningResearch
            | Self::LearningReference
            | Self::LearningReferenceReview => maximum != LEARNING_TOKENS,
        } {
            return Err(BrainRecordError::Binding);
        }
        Ok(())
    }
    pub(crate) fn check_tools(self, tools: &AllowedTools) -> Result<(), BrainRecordError> {
        if self != Self::Navigation {
            for schema in tools.schemas() {
                let allowed = [
                    ToolKind::DiscoverCapabilities,
                    ToolKind::SearchReferences,
                    ToolKind::SubmitDanceCandidate,
                    ToolKind::TrialDanceCandidate,
                    ToolKind::ExecuteDanceCandidate,
                    ToolKind::CancelTask,
                ]
                .iter()
                .any(|kind| schema["name"] == kind.name())
                    || (matches!(
                        self,
                        Self::LearningMemory
                            | Self::LearningMemoryCompact
                            | Self::LearningContext
                            | Self::LearningContextWindow
                            | Self::LearningContextRecovery
                            | Self::LearningEvidence
                            | Self::LearningResearch
                            | Self::LearningReference
                            | Self::LearningReferenceReview
                    ) && schema["name"] == ToolKind::ReadMemory.name())
                    || (matches!(
                        self,
                        Self::LearningContext
                            | Self::LearningContextWindow
                            | Self::LearningContextRecovery
                            | Self::LearningEvidence
                            | Self::LearningResearch
                            | Self::LearningReference
                            | Self::LearningReferenceReview
                    ) && schema["name"] == ToolKind::ReadContext.name())
                    || (self.is_evidence() && schema["name"] == ToolKind::ReadEvidence.name())
                    || (matches!(
                        self,
                        Self::LearningResearch
                            | Self::LearningReference
                            | Self::LearningReferenceReview
                    ) && schema["name"] == ToolKind::ReadResearchDocument.name())
                    || (self == Self::LearningReference
                        && schema["name"] == ToolKind::SelectResearchReference.name())
                    || (self == Self::LearningReferenceReview
                        && schema["name"] == ToolKind::ReviewResearchReference.name());
                if !allowed {
                    return Err(BrainRecordError::Binding);
                }
            }
        }
        Ok(())
    }
    pub(crate) const fn rules(self) -> ConversationRules {
        ConversationRules {
            history: self.history(),
            maximum_correction_tools: if matches!(self, Self::LearningReferenceReview) {
                4
            } else {
                3
            },
            proposals: if matches!(
                self,
                Self::LearningContextRecovery
                    | Self::LearningEvidence
                    | Self::LearningResearch
                    | Self::LearningReference
                    | Self::LearningReferenceReview
            ) {
                crate::tools::ProposalMode::RejectUnknown
            } else {
                crate::tools::ProposalMode::Strict
            },
        }
    }
    pub(crate) const fn history(self) -> crate::brain::window::HistoryMode {
        match self {
            Self::LearningReferenceReview => {
                crate::brain::window::HistoryMode::LearningSearchOutcome
            }
            Self::LearningResearch | Self::LearningReference => {
                crate::brain::window::HistoryMode::LearningRetainedReference
            }
            Self::LearningEvidence => {
                crate::brain::window::HistoryMode::LearningEvidenceSharedMetadata
            }
            Self::LearningContextRecovery => {
                crate::brain::window::HistoryMode::LearningFeedbackCompact
            }
            Self::LearningContextWindow => crate::brain::window::HistoryMode::LearningContext,
            _ => crate::brain::window::HistoryMode::Standard,
        }
    }
}
pub(crate) fn request(root: &BrainRecord, request: &BrainRecord) -> Result<(), BrainRecordError> {
    let mode = Mode::read(root)?;
    let expected = mode.rules().proposals.profile();
    if request.payload()["request"]["metadata"].get(crate::tools::PROPOSAL_REJECTION_KEY)
        != expected.as_ref()
    {
        return Err(BrainRecordError::Binding);
    }
    mode.check_maximum(
        request.payload()["maximum_tokens"]
            .as_u64()
            .ok_or(BrainRecordError::Binding)?,
    )?;
    if mode != Mode::Navigation {
        mode.check_tools(
            &crate::brain_record_tools::original(request)?.ok_or(BrainRecordError::Binding)?,
        )?;
    }
    Ok(())
}
