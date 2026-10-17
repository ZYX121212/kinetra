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
}
impl Mode {
    pub(crate) fn annotate(self, root: &mut Value) {
        let name = match self {
            Self::Navigation => return,
            Self::Learning => "bounded-learning-v1",
            Self::LearningMemory => "bounded-learning-memory-v1",
            Self::LearningMemoryCompact => "bounded-learning-memory-v2",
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
            _ => Err(BrainRecordError::Binding),
        }
    }
    pub(crate) fn check_maximum(self, maximum: u64) -> Result<(), BrainRecordError> {
        if match self {
            Self::Navigation => maximum == 0 || maximum > crate::MAX_TOTAL_TOKENS,
            Self::Learning | Self::LearningMemory | Self::LearningMemoryCompact => {
                maximum != LEARNING_TOKENS
            }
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
                    || (matches!(self, Self::LearningMemory | Self::LearningMemoryCompact)
                        && schema["name"] == ToolKind::ReadMemory.name());
                if !allowed {
                    return Err(BrainRecordError::Binding);
                }
            }
        }
        Ok(())
    }
}
pub(crate) fn request(root: &BrainRecord, request: &BrainRecord) -> Result<(), BrainRecordError> {
    let mode = Mode::read(root)?;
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
